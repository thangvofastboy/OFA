//! What a cleanup run changed: free space per mount before the scan and
//! after the run, and what each group freed by its own account. The two
//! differ on purpose: other programs write meanwhile, and Btrfs or ZFS
//! snapshots may keep removed blocks.

use super::{
    ItemKind, SystemPart,
    remove::{Freed, Target},
};
use crate::disks::Mount;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, PoisonError},
    thread,
};

/// Declares [`Group`] and the list of its groups that are not system
/// parts from one table, so a new group cannot be left out of
/// [`Group::all`].
macro_rules! groups {
    ($($group:ident),+ $(,)?) => {
        /// The group of the cleanup an item belongs to, as its report shows
        /// it: the system part of the drawer splits by what each command
        /// cleans. Declaration order is the order a report lists them. On
        /// the wire each is one snake_case name, a system part by its own.
        #[derive(
            Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
        )]
        #[serde(rename_all = "snake_case")]
        pub(crate) enum Group {
            $($group,)+
            // Last: serde tries an untagged variant only after the named ones.
            #[serde(untagged)]
            System(SystemPart),
        }

        impl Group {
            const OWN: &[Self] = &[$(Self::$group),+];
        }
    };
}

groups! {
    Worktrees,
    Caches,
    Docker,
    DevCaches,
    AppCaches,
    TempFiles,
    Logs,
    IdeCaches,
}

impl Group {
    /// Every group, in report order.
    pub(crate) fn all() -> impl Iterator<Item = Self> {
        Self::OWN
            .iter()
            .copied()
            .chain(SystemPart::ALL.iter().copied().map(Self::System))
    }

    pub(crate) fn of(target: &Target) -> Self {
        ItemKind::of(target).into()
    }
}

/// The one place an item's kind picks its group.
impl From<ItemKind> for Group {
    fn from(kind: ItemKind) -> Self {
        match kind {
            ItemKind::AppCache => Self::AppCaches,
            ItemKind::AptCache => Self::System(SystemPart::AptCache),
            ItemKind::AptPackage => Self::System(SystemPart::Packages),
            ItemKind::BuildCache
            | ItemKind::Container
            | ItemKind::Image
            | ItemKind::RunningContainer
            | ItemKind::Volume => Self::Docker,
            ItemKind::Cache => Self::Caches,
            ItemKind::Coredump => Self::System(SystemPart::Coredumps),
            ItemKind::CrashReport => Self::System(SystemPart::CrashReports),
            ItemKind::DevCache => Self::DevCaches,
            ItemKind::IdeCache => Self::IdeCaches,
            ItemKind::Journal => Self::System(SystemPart::Journal),
            ItemKind::Prune | ItemKind::Workspace => Self::Worktrees,
            ItemKind::RotatedLogs => Self::System(SystemPart::RotatedLogs),
            ItemKind::SnapRevision => Self::System(SystemPart::Snaps),
            ItemKind::SnapUserData => Self::AppCaches,
            ItemKind::SnapdCache => Self::System(SystemPart::SnapdCache),
            ItemKind::TempEntry | ItemKind::Trash => Self::TempFiles,
            ItemKind::UserLog => Self::Logs,
        }
    }
}

/// The bytes each group freed, as each removal measured them: the local
/// removal records every item it finished, and the window adds the
/// workspace worktrees the daemon confirmed gone.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct FreedByGroup(BTreeMap<Group, Freed>);

impl FreedByGroup {
    pub(crate) fn add(&mut self, target: &Target, freed: Freed) {
        self.0.entry(Group::of(target)).or_default().add(freed);
    }

    /// Each group that freed anything, in report order.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (Group, Freed)> + '_ {
        self.0.iter().map(|(group, freed)| (*group, *freed))
    }
}

/// Mounts read on a thread of their own, so a hung network mount can stall
/// that thread and nothing else. Empty until the read finishes.
#[derive(Clone, Debug, Default)]
pub(crate) struct Snapshot(Arc<Mutex<Option<Vec<Mount>>>>);

impl Snapshot {
    /// Starts reading the mounts that matter to a cleanup.
    pub(crate) fn start() -> Self {
        let slot = Self::default();
        let writer = slot.clone();
        // If the thread cannot start the snapshot stays empty: no report
        // of space, nothing else lost.
        let _ = thread::Builder::new()
            .name("ofa-cleanup-space".into())
            .spawn(move || writer.set(crate::disks::read(crate::disks::cleanup_paths())));
        slot
    }

    /// A snapshot already holding `mounts`.
    pub(crate) fn ready(mounts: Vec<Mount>) -> Self {
        let slot = Self::default();
        slot.set(mounts);
        slot
    }

    pub(crate) fn set(&self, mounts: Vec<Mount>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(mounts);
    }

    /// The mounts, or `None` while they are still being read.
    pub(crate) fn get(&self) -> Option<Vec<Mount>> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// The two snapshots of one run: `before` belongs to the scan the run
/// started from and `after` to the run's end.
#[derive(Clone, Debug, Default)]
pub(crate) struct RunSpace {
    pub(crate) after: Snapshot,
    after_started: bool,
    pub(crate) before: Snapshot,
}

/// One mount's free space before and after.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MountChange {
    pub(crate) after: u64,
    pub(crate) before: u64,
    pub(crate) mount: Mount,
}

impl MountChange {
    /// Space gained; negative when something else wrote more than was freed.
    pub(crate) fn gained(&self) -> i128 {
        i128::from(self.after) - i128::from(self.before)
    }
}

impl RunSpace {
    /// A run starting from the scan whose space is `scan`. A scan whose
    /// read is still pending gives an empty `before`, never a pending one:
    /// the run then reports no space instead of waiting on a stale read.
    pub(crate) fn begin(scan: &Snapshot) -> Self {
        Self {
            after: Snapshot::default(),
            after_started: false,
            before: if scan.get().is_some() {
                scan.clone()
            } else {
                Snapshot::ready(Vec::new())
            },
        }
    }

    /// A run on another device, whose space after it is set by
    /// [`Self::set_after`]: no read of this machine's disks ever starts.
    pub(crate) fn begin_elsewhere(scan: &Snapshot) -> Self {
        Self {
            after_started: true,
            ..Self::begin(scan)
        }
    }

    /// The space after a run on another device, as that device told it.
    pub(crate) fn set_after(&mut self, after: Snapshot) {
        self.after_started = true;
        self.after = after;
    }

    /// Starts reading the space after the run, once; the snapshot to watch
    /// when this call started it.
    pub(crate) fn finish(&mut self) -> Option<Snapshot> {
        if std::mem::replace(&mut self.after_started, true) {
            return None;
        }
        self.after = Snapshot::start();
        Some(self.after.clone())
    }

    /// The mounts read both times; `None` while either read is pending.
    pub(crate) fn changes(&self) -> Option<Vec<MountChange>> {
        let (before, after) = (self.before.get()?, self.after.get()?);
        let changes = before
            .iter()
            .filter_map(|before| {
                let after = after
                    .iter()
                    .find(|after| after.mount_point == before.mount_point)?;
                Some(MountChange {
                    after: after.available,
                    before: before.available,
                    mount: after.clone(),
                })
            })
            .collect();
        Some(changes)
    }
}
