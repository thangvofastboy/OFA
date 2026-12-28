//! Clean up on an SSH device: what its scan offers, and the remover that
//! takes nothing else. v1 offers, user level only, the dev tool caches that
//! start ticked and Docker's dangling images and build cache
//! (`docs/plans/2026-12-25-cleanup-remote-hosts.md`). Its scan runs a
//! read-only script there (`scan`) and its removal a script that checks
//! every item again before it goes (`removal`). Nothing found here is ever
//! handed to that remover, nor anything found there to this machine's.
mod docker;
mod parse;
mod removal;
mod scan;
mod script;
mod table;
#[cfg(test)]
mod tests;

use super::{
    home::FileId,
    overview::{ItemKind, Size},
    remove::{Freed, Message, Outcome, Reason, Selection, Skipped, Target},
};
pub(crate) use docker::{DockerPin, DockerSkipped};
pub(crate) use parse::{DeviceId, Why};
#[cfg(test)]
pub(crate) use removal::remove_with;
pub(crate) use removal::{Failure, Pins, Removed, Trigger};
pub(crate) use scan::{Refused, Scanned, scan};
#[cfg(test)]
pub(crate) use scan::{Runner, scan_with};
use std::sync::atomic::{AtomicBool, Ordering};

/// One thing an SSH device's scan offered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Item {
    // keep-sorted start
    /// Docker's build cache on the device's own daemon.
    BuildCache { kib: u64 },
    /// A dev tool cache of the remote table: `row` names its row, `path`
    /// is its folder as the device resolved it, `file` that folder there.
    /// `busy` while a program of its row runs.
    DevCache {
        busy: bool,
        file: FileId,
        kib: u64,
        path: String,
        row: &'static str,
    },
    /// A dangling image, by its `sha256:` id.
    Image { id: String, kib: u64 },
    // keep-sorted end
}

impl Item {
    /// Its size as the device's scan counted it, never exact: `du` rounds
    /// to KiB and another hard link may keep a cache's blocks, and Docker's
    /// images share layers.
    pub(crate) fn size(&self) -> Size {
        let (Self::BuildCache { kib } | Self::DevCache { kib, .. } | Self::Image { kib, .. }) =
            self;
        Size {
            bytes: kib.saturating_mul(1024),
            exact: false,
        }
    }
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("the SSH device stopped when cancelled")]
    Cancelled,
    #[error("the SSH device is not the one the scan ran on, or could not say which it is")]
    Device,
    #[error("clean up on SSH devices supports Linux hosts for now; this one says {uname:?}")]
    NotLinux { uname: String },
    #[error(transparent)]
    Output(#[from] parse::Error),
    #[error("the SSH device refused the removal request")]
    RefusedRequest,
    #[error("clean up on an SSH device never runs as root")]
    Root,
    #[error("the SSH device could not finish")]
    Script(#[source] herdr_client::Error),
    #[error("the SSH device took too long")]
    TimedOut,
    #[error("the SSH device lacks rm, stat, ps, id, df, awk or grep in /usr/bin or /bin")]
    Tools,
    #[error("clean up on the SSH device {host} is not available yet")]
    Unavailable { host: String },
    #[error("a pane's folder name cannot be checked safely")]
    UnsafePaneFolder,
    // keep-sorted end
}

/// What a removal on an SSH device needs besides its items: the device,
/// the folders its panes are in now, the scan's Docker pin, and who
/// started it, which sets its batch size.
#[derive(Debug)]
pub(crate) struct Run {
    /// The id the scan's device named itself by; None refuses the removal.
    pub(crate) device_id: Option<DeviceId>,
    pub(crate) docker: Option<DockerPin>,
    pub(crate) host: crate::teleport::Host,
    pub(crate) open: Vec<String>,
    pub(crate) trigger: Trigger,
}

#[cfg(test)]
pub(crate) use removal::AUTO_REMOTE_BATCH;

/// The number of the remote table's row `name` and its folder's suffix,
/// as a fake device's answer names them.
#[cfg(test)]
pub(crate) fn row_of(name: &str) -> Option<(usize, &'static str)> {
    table::rows()
        .into_iter()
        .enumerate()
        .find(|(_, row)| row.name == name)
        .map(|(n, row)| (n, row.suffix))
}

/// What an SSH device's scan offers, as the items a selection names.
pub(crate) fn offered(items: Vec<Item>) -> Vec<super::Item> {
    items.into_iter().map(super::Item::remote).collect()
}

/// Removes `selection`, whose scan ran on an SSH device, on that device.
/// Anything found on this machine, its workspace worktrees included, is
/// refused as found on another device, and without its [`Run`] nothing
/// goes. Blocking and minutes long: run it on a thread of its own.
pub(super) fn remove(
    selection: Selection,
    cancelled: &AtomicBool,
    progress: impl FnMut(Message),
) -> Outcome {
    remove_by(selection, cancelled, progress, |run, items, cancelled| {
        removal::remove(
            &run.host,
            &run.open,
            Pins {
                device_id: run.device_id.as_ref(),
                docker: run.docker.as_ref(),
            },
            items,
            run.trigger,
            cancelled,
        )
    })
}

/// [`remove`] through `runner` standing in for the device.
#[cfg(test)]
pub(crate) fn remove_through(
    selection: Selection,
    runner: &mut Runner<'_>,
    cancelled: &AtomicBool,
) -> Outcome {
    remove_by(
        selection,
        cancelled,
        |_| {},
        |run, items, cancelled| {
            remove_with(
                runner,
                &run.open,
                Pins {
                    device_id: run.device_id.as_ref(),
                    docker: run.docker.as_ref(),
                },
                items,
                run.trigger,
                std::time::Duration::from_secs(30),
                cancelled,
            )
        },
    )
}

fn remove_by(
    mut selection: Selection,
    cancelled: &AtomicBool,
    // The script tells each item's end only once its batch ends, so the
    // drawer shows the run as one step rather than a count that stands still.
    _progress: impl FnMut(Message),
    remove: impl FnOnce(&Run, &[Item], &AtomicBool) -> removal::Removal,
) -> Outcome {
    let run = selection.take_remote();
    let (items, skipped) = selection.without_workspaces(|| Reason::WrongDevice);
    let mut outcome = Outcome {
        skipped,
        ..Outcome::default()
    };
    let mut mine = Vec::new();
    for item in items {
        match item.target() {
            Target::Remote(found) => {
                let found = found.clone();
                mine.push((item, found));
            }
            _ => outcome.skipped.push(Skipped {
                item,
                reason: Reason::WrongDevice,
            }),
        }
    }
    let stop = cancelled.load(Ordering::Relaxed);
    let Some(run) = run.filter(|_| !stop) else {
        let skipped = mine.into_iter().map(|(item, _)| Skipped {
            item,
            reason: if stop {
                Reason::Cancelled
            } else {
                Reason::Unsupported
            },
        });
        outcome.skipped.extend(skipped);
        return outcome;
    };
    if mine.is_empty() {
        return outcome;
    }
    let found: Vec<Item> = mine.iter().map(|(_, found)| found.clone()).collect();
    let removal = remove(&run, &found, cancelled);
    outcome.free_kib = removal.free_kib;
    let stopped = removal.stopped.as_ref();
    let results = removal
        .results
        .into_iter()
        .chain(std::iter::repeat(Removed::NotStarted));
    for ((item, _), result) in mine.into_iter().zip(results) {
        match result.reason() {
            Ok(kib) => {
                let size = Size {
                    bytes: kib.saturating_mul(1024),
                    exact: false,
                };
                let freed = Freed::of(ItemKind::of(item.target()), Some(size));
                outcome.record(item, freed);
            }
            Err(reason) => {
                let reason = match result {
                    Removed::NotStarted => not_started(stopped),
                    _ => reason,
                };
                outcome.skipped.push(Skipped { item, reason });
            }
        }
    }
    outcome
}

/// Why an item the device never got to stayed: the refusal that stopped
/// the whole run, when there was one.
fn not_started(stopped: Option<&Error>) -> Reason {
    let failure = match stopped {
        Some(Error::Cancelled) => return Reason::Cancelled,
        Some(Error::Device) => Failure::Device,
        Some(Error::RefusedRequest) => Failure::Input,
        Some(Error::Root) => Failure::Root,
        Some(Error::Tools) => Failure::Tools,
        Some(Error::UnsafePaneFolder) => Failure::PaneFolder,
        _ => Failure::NotStarted,
    };
    Reason::Failed(failure.into())
}
