//! What a cleanup run changed: free space per mount before the scan and
//! after the run, and what each group freed by its own account. The two
//! differ on purpose: other programs write meanwhile, and Btrfs or ZFS
//! snapshots may keep removed blocks.

use super::remove::{Freed, Item, Target, freed};
use crate::disks::Mount;
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, PoisonError},
    thread,
};

/// The part of the cleanup an item belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Group {
    // Declaration order is the order a report lists them.
    Caches,
    Docker,
    Home,
    System,
    Worktrees,
}

impl Group {
    pub(crate) fn of(target: &Target) -> Self {
        match target {
            Target::Cache(_) => Self::Caches,
            Target::BuildCache { .. }
            | Target::Container { .. }
            | Target::Image { .. }
            | Target::Volume { .. } => Self::Docker,
            Target::Home(_) => Self::Home,
            Target::System(_) => Self::System,
            Target::Prune(_) | Target::Workspace(_) => Self::Worktrees,
        }
    }
}

/// The bytes each group freed, from the items a run removed. `removed` is
/// what the local removal finished plus the workspace worktrees the daemon
/// confirmed gone. A worktree's size is the scan's estimate, so that group
/// is never exact.
#[cfg_attr(not(test), allow(dead_code))] // the report view reads it
pub(crate) fn freed_by_group(removed: &[Item]) -> Vec<(Group, Freed)> {
    let mut groups: BTreeMap<Group, Freed> = BTreeMap::new();
    for item in removed {
        let (bytes, exact) = match item.target() {
            Target::Workspace(tree) => (
                tree.size.map(|size| size.bytes()),
                matches!(tree.size, Some(crate::cleanup::CacheSize::Exact(_))),
            ),
            target => freed(target),
        };
        groups
            .entry(Group::of(item.target()))
            .or_default()
            .add(bytes, exact);
    }
    if let Some(worktrees) = groups.get_mut(&Group::Worktrees) {
        worktrees.exact = false;
    }
    groups.into_iter().collect()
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
    #[cfg_attr(not(test), allow(dead_code))] // the report view reads it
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

    /// Starts reading the space after the run, once; the snapshot to watch
    /// when this call started it.
    pub(crate) fn finish(&mut self) -> Option<Snapshot> {
        if std::mem::replace(&mut self.after_started, true) {
            return None;
        }
        self.after = Snapshot::start();
        Some(self.after.clone())
    }

    /// The mounts read both times; empty while either read is pending.
    #[cfg_attr(not(test), allow(dead_code))] // the report view reads it
    pub(crate) fn changes(&self) -> Vec<MountChange> {
        let (Some(before), Some(after)) = (self.before.get(), self.after.get()) else {
            return Vec::new();
        };
        before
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
            .collect()
    }
}
