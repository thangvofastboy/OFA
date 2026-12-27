//! What an automatic clean up may delete without a dialog: the user's
//! decision is rebuildable things only (caches, safe build artifacts, user
//! logs, merged clean worktrees, dangling Docker images and the build
//! cache). Never the administrator's groups, Docker volumes or containers,
//! the Trash, temp files, snap data, or anything open in a terminal pane.
//!
//! The drawer's and the phone's AI pick keep [`is_safe_auto`]: logs are an
//! allowance of automatic runs only ([`auto_only`]), and [`excluded`] takes
//! out what that pick could otherwise reach. Both matches name every
//! [`Target`] variant, so a new kind of item is excluded until decided.
use super::{
    Item, ItemKind, Selection, Target,
    ai_pick::{AiCandidate, AiPickResult, is_safe_auto},
};
use crate::pull_request::{Input, PullRequest};
use herdr_client::protocol::ClientShellSnapshot;
use std::{collections::HashSet, ops::Deref};

/// The most items one automatic run removes.
pub(crate) const MAX_AUTO_ITEMS: usize = 300;
/// Seconds the countdown after a scan waits before it deletes.
pub(crate) const AUTO_AFTER_SCAN_SECS: u64 = 10;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("Turn junk process clean up on in Settings > Clean up")]
    JunkSettingsOnly,
    #[error(
        "The config does not load now, so this edit may turn junk process clean up on: fix the file by hand, then turn it on in Settings > Clean up"
    )]
    JunkSettingsOnlyUnloadable,
    #[error("an automatic clean up never runs a command as the administrator")]
    NeedsRoot,
    #[error("Turn automatic clean up on in Settings > Clean up")]
    SettingsOnly,
    #[error(
        "The config does not load now, so this edit may turn automatic clean up on: fix the file by hand, then turn it on in Settings > Clean up"
    )]
    SettingsOnlyUnloadable,
    // keep-sorted end
}

/// Which rule decides the items an AI pick may choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Allowance {
    /// An automatic run: [`allowed`].
    Auto,
    /// The drawer's and the phone's pick, which a person confirms:
    /// [`is_safe_auto`].
    Drawer,
}

impl Allowance {
    /// Whether a pick under this allowance may choose `target`.
    pub(crate) fn permits(self, target: &Target, open: bool) -> bool {
        match self {
            Self::Auto => allowed(target, open),
            Self::Drawer => is_safe_auto(target, open),
        }
    }
}

/// Whether an automatic run may delete `target`; `open` is whether a pane
/// is in it ([`super::open_for`]).
pub(crate) fn allowed(target: &Target, open: bool) -> bool {
    (is_safe_auto(target, open) || auto_only(target, open)) && !excluded(target)
}

/// What only an automatic run may pick: user logs, which no scan ticks.
fn auto_only(target: &Target, open: bool) -> bool {
    match target {
        Target::Home(entry) => entry.kind == ItemKind::UserLog && !open,
        Target::BuildCache { .. }
        | Target::Cache(_)
        | Target::Container { .. }
        | Target::Image { .. }
        | Target::Prune(_)
        | Target::Remote(_)
        | Target::Running { .. }
        | Target::System(_)
        | Target::Volume { .. }
        | Target::Workspace(_) => false,
    }
}

/// What an automatic run never deletes, whatever the pick says.
fn excluded(target: &Target) -> bool {
    match target {
        // The drawer's pick allows some of these, all run as the administrator.
        Target::System(_) => true,
        // Ticked or not: what a person put there or a snap keeps.
        Target::Home(entry) => matches!(
            entry.kind,
            ItemKind::SnapUserData | ItemKind::TempEntry | ItemKind::Trash
        ),
        Target::Container { .. }
        | Target::Prune(_)
        | Target::Running { .. }
        | Target::Volume { .. } => true,
        // An SSH device offers only its dev tool caches and Docker leftovers.
        Target::BuildCache { .. }
        | Target::Cache(_)
        | Target::Image { .. }
        | Target::Remote(_)
        | Target::Workspace(_) => false,
    }
}

/// How much one automatic run may remove.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Limits {
    pub(crate) max_bytes: u64,
    pub(crate) max_items: usize,
}

/// What an automatic run will remove, in scan order.
#[derive(Debug, Default)]
pub(crate) struct AutoPlan {
    pub(crate) bytes: u64,
    /// The scan's index of each of `items`.
    pub(crate) ids: Vec<usize>,
    pub(crate) items: Vec<Item>,
    /// The cap left picked and allowed items out.
    pub(crate) over_cap: bool,
}

/// The pick's items an automatic run removes: `items` are the scan's, by
/// index, and `candidates` the lines the pick chose from, in scan order.
/// Each picked item is checked again against [`allowed`] with its target,
/// since the pick may come from Claude; unknown and repeated indices are
/// dropped. The run stops adding at the first item past `limits`.
pub(crate) fn plan(
    items: &[Item],
    candidates: &[AiCandidate],
    pick: &AiPickResult,
    limits: Limits,
) -> AutoPlan {
    let picked: HashSet<usize> = pick.indices.iter().copied().collect();
    let mut seen = HashSet::new();
    let mut plan = AutoPlan::default();
    for candidate in candidates {
        if !picked.contains(&candidate.index) || !seen.insert(candidate.index) {
            continue;
        }
        let Some(item) = items.get(candidate.index) else {
            continue;
        };
        if !allowed(item.target(), candidate.open) {
            continue;
        }
        let bytes = plan.bytes.saturating_add(candidate.bytes);
        if plan.items.len() >= limits.max_items || bytes > limits.max_bytes {
            plan.over_cap = true;
            break;
        }
        plan.bytes = bytes;
        plan.ids.push(candidate.index);
        plan.items.push(item.clone());
    }
    plan
}

impl AutoPlan {
    /// The removal's selection, refused when anything in it would run a
    /// command as the administrator. Polkit is never remembered for it.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "automatic runs start from P4.T9 on")
    )]
    pub(crate) fn selection<R: Deref<Target = PullRequest>>(
        self,
        snapshot: &ClientShellSnapshot,
        pull_request: impl Fn(&Input) -> Option<R>,
    ) -> Result<Selection, Error> {
        // Not `cleanup::prompts`: it reads this machine's Polkit state and
        // lets the apt clean and the journal through, so it would neither
        // be the same in every run nor refuse every administrator's item.
        if self
            .items
            .iter()
            .any(|item| matches!(item.target(), Target::System(_)))
        {
            return Err(Error::NeedsRoot);
        }
        Ok(Selection::new(self.items, snapshot, pull_request).with_remember_polkit(false))
    }
}

#[cfg(test)]
mod tests;
