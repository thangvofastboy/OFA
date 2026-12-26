//! Clean up on an SSH device: what its scan offers, and the remover that
//! takes nothing else. v1 offers, user level only, the dev tool caches that
//! start ticked and Docker's dangling images and build cache
//! (`docs/plans/2026-12-25-cleanup-remote-hosts.md`). Its scan and removal
//! scripts are still to come, so until then every item is refused, and
//! never handed to this machine's remover instead.
use super::{
    home::FileId,
    overview::Size,
    remove::{Message, Outcome, Reason, Selection, Skipped, Target},
};
use std::sync::atomic::{AtomicBool, Ordering};

/// One thing an SSH device's scan offered.
// Built by that scan, which comes with its script; until then only tests
// make one.
#[cfg_attr(not(test), allow(dead_code))]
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
    #[error("clean up on the SSH device {host} is not available yet")]
    Unavailable { host: String },
    // keep-sorted end
}

/// Removes `selection`, whose scan ran on an SSH device. Anything found on
/// this machine, its workspace worktrees included, is refused as found on
/// another device; the device's own items wait for its removal script.
pub(super) fn remove(
    selection: Selection,
    cancelled: &AtomicBool,
    mut progress: impl FnMut(Message),
) -> Outcome {
    let (items, skipped) = selection.without_workspaces(|| Reason::WrongDevice);
    let mut outcome = Outcome {
        skipped,
        ..Outcome::default()
    };
    let total = items.len();
    for (done, item) in items.into_iter().enumerate() {
        progress(Message::Next {
            done,
            item: item.clone(),
            total,
        });
        let reason = match item.target() {
            _ if cancelled.load(Ordering::Relaxed) => Reason::Cancelled,
            Target::Remote(_) => Reason::Unsupported,
            _ => Reason::WrongDevice,
        };
        outcome.skipped.push(Skipped { item, reason });
    }
    outcome
}
