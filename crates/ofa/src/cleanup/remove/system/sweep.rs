//! Running the administrator's sweeps through the helper and measuring
//! what they freed. A sweep only ever runs inside the helper script, where
//! its directory is checked again as root; here it is checked before the
//! batch, and previewed again once the batch ended.

use super::apt_freed;
use crate::cleanup::{
    CacheSize,
    remove::{Changed, Freed, Item, Outcome, Reason, Skipped, Target},
    system::{Entry, Part, sweep::preview},
};
use std::{path::Path, time::SystemTime};

/// A sweep checked again just before the batch.
pub(super) struct PreparedSweep {
    /// What it would delete then; `None` where only root can read it.
    before: Option<CacheSize>,
    pub(super) item: Item,
    /// Whom its directory must belong to: root, but for tests.
    owner: u32,
    pub(super) part: Part,
}

/// Adds each of `items`' sweeps to `sweeps` whose directory is still a real
/// one `owner` owns and still holds something to delete; the others stayed,
/// as [`Changed::Gone`]. A second item for the same part, or one that is not
/// a sweep, is refused.
pub(super) fn prepare_sweeps(
    root: &Path,
    owner: u32,
    items: Vec<Item>,
    sweeps: &mut Vec<PreparedSweep>,
    outcome: &mut Outcome,
) {
    for item in items {
        let part = match item.target() {
            Target::System(Entry::Sweep { part, .. })
                if !sweeps.iter().any(|sweep| sweep.part == *part) =>
            {
                *part
            }
            _ => {
                outcome.skipped.push(Skipped {
                    item,
                    reason: Reason::Unsupported,
                });
                continue;
            }
        };
        match preview(root, part, owner, SystemTime::now()) {
            Some(Entry::Sweep { size, .. }) => sweeps.push(PreparedSweep {
                before: size,
                item,
                owner,
                part,
            }),
            _ => outcome.skipped.push(Skipped {
                item,
                reason: Reason::Changed(Changed::Gone),
            }),
        }
    }
}

/// What `sweep` freed once the batch succeeded: what it held before less
/// what the preview offers now, with [`apt_freed`]'s bounds. A preview that
/// offers nothing now left nothing to delete. What only root can read stays
/// unknown: at least nothing.
pub(super) fn sweep_freed(root: &Path, sweep: &PreparedSweep) -> Freed {
    let Some(before) = sweep.before else {
        return apt_freed(CacheSize::AtLeast(0), Some(CacheSize::Exact(0)));
    };
    let after = match preview(root, sweep.part, sweep.owner, SystemTime::now()) {
        Some(Entry::Sweep { size, .. }) => size,
        _ => Some(CacheSize::Exact(0)),
    };
    apt_freed(before, after)
}

#[cfg(test)]
mod tests;
