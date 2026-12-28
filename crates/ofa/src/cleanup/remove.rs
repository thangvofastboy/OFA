//! Removing what a scan offered, one item at a time after the user confirms.
//! Only items minted from a [`Report`] are accepted, and each is checked
//! again just before it goes: whatever changed since the scan is skipped
//! with its reason, never removed anyway. Nothing here forces: the one
//! option of that kind is `builder prune -f`, which only skips its prompt.
//!
//! Workspace worktrees are not removed here. [`remove`] probes them last,
//! and the window then asks the daemon through `merged_cleanup`'s own
//! `worktree.remove`, after [`verdict`] decides them again against the live
//! snapshot.

#[cfg(target_os = "linux")]
mod home;
mod local;
mod outcome;
mod selection;
#[cfg(target_os = "linux")]
mod stop;
#[cfg(target_os = "linux")]
mod system;

use super::{
    Error as ScanError, Report,
    caches::Cache,
    docker::{Container, Docker, Image, Volume, running::RunningUnit},
    home::Entry as HomeEntry,
    worktrees::{Prune, Worktree, WorktreeState},
};
use crate::{merged_cleanup::Skip, pull_request::Origin};
use std::{path::PathBuf, sync::atomic::AtomicBool};

#[cfg(all(test, target_os = "linux"))]
pub(super) use home::{
    Checks as HomeChecks, Error as HomeRemoveError, Rules as HomeRules, refuse_mounts,
    remove_with as remove_home_with,
};
#[cfg(all(test, target_os = "linux"))]
pub(super) use local::remove_cache_with;
#[cfg(test)]
pub(super) use local::{Command, Privileged, RELIST, Tools, listed, remove_with};
#[cfg(test)]
pub(in crate::cleanup) use outcome::command_line;
pub(crate) use outcome::{Freed, Message, Outcome, Progress, Requested, confirmed};
pub(crate) use selection::{Probed, Refused, Selection, WorkspaceJob, probe_workspace, verdict};
#[cfg(target_os = "linux")]
pub(crate) use stop::{Error as StopError, stop_checked};
#[cfg(target_os = "linux")]
pub(crate) use system::prompts;
#[cfg(all(test, target_os = "linux"))]
pub(crate) use system::prompts_for;
#[cfg(all(test, target_os = "linux"))]
pub(super) use system::{
    Error as SystemRemoveError, State as PackageState, Stayed, apt_clean_args, apt_freed,
    dpkg_remove_args, dpkg_status_args, ended, journal_vacuum_args, package_freed, parse_status,
    pkexec_args, refused, removed, snap_remove_args, tail,
};

/// How many password prompts removing `items` asks: none where there are
/// no system groups.
#[cfg(not(target_os = "linux"))]
pub(crate) fn prompts(_: &[Item]) -> usize {
    0
}

#[cfg(all(test, not(target_os = "linux")))]
pub(crate) fn prompts_for(_: &[Item], _: bool) -> usize {
    0
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("could not check again before removing")]
    Check(#[source] Box<ScanError>),
    #[error("the removal failed")]
    Command(#[source] Box<ScanError>),
    #[error("could not delete {}", path.display())]
    Delete {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[cfg(target_os = "linux")]
    #[error(transparent)]
    Home(#[from] home::Error),
    #[error("could not check the worktree again")]
    Probe(#[source] Box<crate::Error>),
    #[error("could not ask the daemon to remove the worktree")]
    Queue(#[source] Box<crate::Error>),
    #[error("could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Remote(#[from] super::remote::Failure),
    #[cfg(target_os = "linux")]
    #[error(transparent)]
    Stop(#[from] stop::Error),
    #[cfg(target_os = "linux")]
    #[error(transparent)]
    System(#[from] system::Error),
    // keep-sorted end
}

/// What an item is. Anyone may read it; only a [`Report`] makes an [`Item`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    // keep-sorted start
    BuildCache {
        host: String,
        size: u64,
    },
    Cache(Cache),
    Container {
        container: Container,
        host: String,
    },
    Home(HomeEntry),
    Image {
        host: String,
        image: Image,
    },
    Prune(Prune),
    /// Found on an SSH device; only that device's remover takes it.
    Remote(super::remote::Item),
    /// Running containers to stop, never to remove.
    Running {
        host: String,
        unit: RunningUnit,
    },
    System(super::system::Entry),
    Volume {
        host: String,
        volume: Volume,
    },
    Workspace(Worktree),
    // keep-sorted end
}

/// One thing the scan offered for removal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Item(Target);

impl Item {
    pub(crate) fn target(&self) -> &Target {
        &self.0
    }

    /// What an SSH device's scan offered.
    pub(in crate::cleanup) fn remote(item: super::remote::Item) -> Self {
        Self(Target::Remote(item))
    }
}

/// Removes `selection` on the device its scan ran on
/// ([`Selection::with_origin`]): this machine's remover never takes an SSH
/// device's item, and that device's remover nothing found here. Blocking
/// and minutes long: run it on a thread of its own.
pub(crate) fn remove(
    selection: Selection,
    cancelled: &AtomicBool,
    progress: impl FnMut(Message),
) -> Outcome {
    match selection.origin() {
        Origin::Local => local::remove(selection, cancelled, progress),
        Origin::Ssh(_) => super::remote::remove(selection, cancelled, progress),
    }
}

impl Report {
    /// Everything this report offers for removal: caches, this machine's
    /// Docker leftovers on the host that was scanned and its running units
    /// to stop, what the home groups found, prunable worktree metadata,
    /// what the system groups found, and removable workspace worktrees.
    /// Kept or unknown worktrees and unmanaged checkouts are never offered.
    pub(crate) fn items(&self) -> Vec<Item> {
        let mut items: Vec<Item> = self
            .caches
            .found
            .iter()
            .cloned()
            .map(|cache| Item(Target::Cache(cache)))
            .collect();
        if let Docker::Local { host, items: found } = &self.docker {
            let host = || host.clone();
            items.extend(found.offered.iter().map(|unit| {
                Item(Target::Running {
                    host: host(),
                    unit: unit.clone(),
                })
            }));
            items.extend(found.images.iter().map(|image| {
                Item(Target::Image {
                    host: host(),
                    image: image.clone(),
                })
            }));
            items.extend(found.containers.iter().map(|container| {
                Item(Target::Container {
                    container: container.clone(),
                    host: host(),
                })
            }));
            items.extend(
                found
                    .build_cache
                    .filter(|size| *size > 0)
                    .map(|size| Item(Target::BuildCache { host: host(), size })),
            );
            items.extend(found.volumes.iter().map(|volume| {
                Item(Target::Volume {
                    host: host(),
                    volume: volume.clone(),
                })
            }));
        }
        items.extend(self.home.found.iter().cloned().map(Target::Home).map(Item));
        items.extend(
            self.worktrees
                .prune
                .iter()
                .filter(|prune| !prune.entries.is_empty())
                .map(|prune| Item(Target::Prune(prune.clone()))),
        );
        // What runs as the administrator goes after everything in process.
        items.extend(
            self.system
                .found
                .iter()
                .cloned()
                .map(Target::System)
                .map(Item),
        );
        items.extend(
            self.worktrees
                .workspaces
                .iter()
                .filter(|tree| tree.state == WorktreeState::Removable)
                .map(|tree| Item(Target::Workspace(tree.clone()))),
        );
        items
    }
}

/// What differs from the scan, so an item was left alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Changed {
    // keep-sorted start
    /// The daemon restarted; its workspace IDs are new.
    Boot,
    /// Docker would now talk to another daemon than the one scanned.
    Endpoint,
    /// Git ignores it no longer, or now tracks a file in it.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    GitKeeps,
    /// It is no longer there.
    Gone,
    /// An SSH device's cache is the home folder now, or holds it.
    Home,
    /// It is in use now: a toolchain became the default or an override.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux removes home entries
    InUse,
    /// It is now a symbolic link.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    Link,
    /// A package is now installed by hand.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux has system groups
    Manual,
    /// Its kind's marker beside it is gone.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    MarkerGone,
    /// Something is mounted at or in a home entry.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux removes home entries
    Mounted,
    /// Its path now resolves elsewhere, or out of its checkout.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    Moved,
    /// An SSH device's cache name now holds a character its checks refuse.
    Name,
    /// The image is tagged or the volume is used again.
    NoLongerDangling,
    /// A running container stopped, restarted, or is gone.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux stops containers
    NoLongerRunning,
    /// The container is running again, or gone.
    NoLongerStopped,
    /// A running unit is in use again: a reason it was offered no longer
    /// holds, or it gained a container.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux stops containers
    NoLongerUnused,
    /// autoremove would no longer remove the package.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux has system groups
    NotAutoremovable,
    /// Something in a temp entry changed within the last week.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux removes home entries
    NotOld,
    /// A terminal pane is open in it now.
    Opened,
    /// A temp entry, or something in it, now belongs to another user.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux removes home entries
    Owner,
    /// `git worktree prune` would now drop something else.
    Prune,
    /// Another folder than the one scanned stands at its path.
    Replaced,
    /// The package belongs to the running kernel, or that is unknown.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux has system groups
    RunningKernel,
    /// The snap revision is no longer a disabled one.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux has system groups
    SnapActive,
    /// A temp entry now holds a socket, FIFO, or device node.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux removes home entries
    Special,
    /// A Rust tool runs, maybe from the toolchain about to go.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux removes home entries
    ToolchainRunning,
    /// A temp entry now holds too much to check in full.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux removes home entries
    TooMany,
    /// The workspace's checkout, branch, or merged pull request changed.
    Workspace,
    /// Another user can write the folder holding it.
    Writable,
    // keep-sorted end
}

/// Why an item was not removed.
#[derive(Debug)]
pub(crate) enum Reason {
    // keep-sorted start
    /// Another worktree removal is waiting on the daemon; try again once
    /// it is answered.
    Busy,
    /// Cancelled before its turn.
    Cancelled,
    Changed(Changed),
    /// The device the scan ran on is gone from the window or not connected.
    Disconnected,
    /// A check or the removal itself failed.
    Failed(Error),
    /// The user is in that workspace now.
    Focused,
    /// One of `merged_cleanup`'s refusals.
    Kept(Skip),
    /// The administrator password was not given for its command.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux has system groups
    NotAuthorized,
    /// An automatic clean up never removes it, whatever it was asked.
    NotAuto,
    /// The window is not on this machine's daemon.
    NotLocal,
    /// The window shows another device than the run's, whose worktrees
    /// its pull request lookups do not cover.
    OtherDevice,
    /// Another package manager held its lock; nothing was changed.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))] // only Linux has system groups
    PackageManagerBusy,
    /// Removing it is not supported on this platform, or not yet.
    Unsupported,
    /// It was found on another device than the one this removal runs on.
    WrongDevice,
    // keep-sorted end
}

#[derive(Debug)]
pub(crate) struct Skipped {
    pub(crate) item: Item,
    pub(crate) reason: Reason,
}
