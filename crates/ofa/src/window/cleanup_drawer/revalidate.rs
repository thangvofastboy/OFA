//! What a waiting clean up checks when it is asked for and again when its
//! countdown ends, for a phone and for an automatic run alike: the same
//! window's latest scan, nothing else waiting or running, the scan's own
//! device still connected on its boot, and each item not open in a pane of
//! that device now. Pane directories come from the pinned snapshot, never
//! from whatever the window shows.
//!
//! A phone's request is refused whole when one item fails, as before. An
//! automatic run skips that item and tells it with its result, and keeps
//! only what [`auto::allowed`] lets it remove, whatever ids it was given.
use super::{
    HerdrWindow,
    phone::{latest_scan_id, lines, pane_cwds, window_id},
    reasons,
    removal::{Requester, Summary},
    report::RunReport,
    rows,
};
use crate::{
    cleanup::{
        Changed, Freed, Item, PhoneRefusal, Reason, RemoteItem, ScanRef, Skipped, Target,
        auto::{self, MAX_AUTO_ITEMS},
        inside, open_for,
    },
    housekeeping::{JobResult, Outcome},
};
use gpui::Window;
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
};

/// Why a waiting clean up may not go ahead.
#[derive(Debug, thiserror::Error)]
pub(super) enum Refusal {
    // keep-sorted start
    /// Only an automatic run's own checks give it.
    #[error(transparent)]
    Auto(#[from] auto::Error),
    #[error(transparent)]
    Phone(#[from] PhoneRefusal),
    // keep-sorted end
}

impl Refusal {
    /// What a phone is told. A phone's checks never give [`Self::Auto`],
    /// which would read as a removal that could not start.
    pub(super) fn into_phone(self) -> PhoneRefusal {
        match self {
            Self::Auto(_) => PhoneRefusal::NotStarted,
            Self::Phone(refusal) => refusal,
        }
    }
}

/// The items that may go, and those an automatic run leaves alone.
#[derive(Debug, Default)]
pub(super) struct Revalidated {
    pub(super) items: Vec<Item>,
    pub(super) skipped: Vec<Skipped>,
}

impl HerdrWindow {
    /// The items `ids` of `scan` name, behind every guard of a waiting
    /// clean up, for `requester`. `also_open` are panes of other windows,
    /// which an automatic run also keeps out of.
    pub(super) fn revalidate(
        &self,
        scan: ScanRef,
        ids: &[usize],
        requester: &Requester,
        also_open: &[PathBuf],
        window: &Window,
    ) -> Result<Revalidated, Refusal> {
        let drawer = self.cleanup_drawer.as_ref().ok_or(PhoneRefusal::Changed)?;
        let listing = drawer.listing().ok_or(PhoneRefusal::Changed)?;
        if scan.window != window_id(window)
            || drawer.stale
            || drawer.scan_id != Some(scan.id)
            || scan.id != latest_scan_id()
        {
            return Err(PhoneRefusal::Changed.into());
        }
        if drawer.removal.is_some() || drawer.confirming {
            return Err(PhoneRefusal::Busy.into());
        }
        // On an SSH device only the person at the computer, and an
        // automatic run while its scope and SSH devices are on.
        let scopes = self.config.cleanup.auto_scopes();
        if drawer.device_label().is_some()
            && super::remote::device_trigger(requester, scopes).is_none()
        {
            return Err(super::remote::device_refusal(requester).into());
        }
        let picked = match requester {
            // Only the lines a phone may tick.
            Requester::Phone(_) => lines::picked(listing, ids)?,
            // The plan's items, which `auto::plan` already decided.
            Requester::Auto(_) | Requester::Desktop => by_id(ids, |id| listing.item(id))?,
        };
        // Never trusted to `auto::plan` alone: nothing of an automatic run
        // asks for the administrator's password.
        if let Requester::Auto(_) = requester
            && picked
                .iter()
                .any(|item| matches!(item.target(), Target::System(_)))
        {
            return Err(auto::Error::NeedsRoot.into());
        }
        // The device the scan ran on, whatever the window shows now.
        let snapshot = self.run_snapshot()?;
        // Worktrees while another device is shown are held back at the
        // start instead, with their reason.
        let shown = self.worktree_block().is_none();
        let cache = &self.menu.pr_cache;
        // shortcut: cwds as given, not resolved, since resolving touches the
        // disk on the UI thread; a pane under a symlink to the worktree is
        // caught by the scan's mark and the daemon's own refusal instead.
        let mut open = pane_cwds(snapshot);
        if let Requester::Auto(_) = requester {
            open.extend_from_slice(also_open);
        }
        let mut checked = Revalidated::default();
        for item in picked {
            let reason = if open_now(item.target(), &open) {
                Some(Reason::Changed(Changed::Opened))
            } else if let Requester::Auto(_) = requester
                && !auto::allowed(item.target(), false)
            {
                Some(Reason::NotAuto)
            } else if let Target::Workspace(tree) = item.target()
                && shown
                && !crate::merged_cleanup::candidates(snapshot, |input| cache.get(input)).any(
                    |candidate| {
                        candidate.workspace == tree.workspace
                            && Some(candidate.number) == tree.number
                    },
                )
            {
                Some(Reason::Changed(Changed::Workspace))
            } else {
                None
            };
            match reason {
                Some(reason) => checked.skipped.push(Skipped { item, reason }),
                None => checked.items.push(item),
            }
        }
        if let Requester::Phone(_) = requester
            && let Some(first) = checked.skipped.first()
        {
            return Err(refusal(&first.item).into());
        }
        Ok(checked)
    }
}

impl HerdrWindow {
    /// The countdown ended with every item skipped: nothing starts, the
    /// claim goes, and the report tells what stayed and why, as a removal
    /// that freed nothing would.
    pub(super) fn nothing_left_to_remove(&mut self, requester: &Requester, skipped: Vec<Skipped>) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        // An automatic run that removed nothing still ran.
        if let Some(mut claim) = drawer.claim.take() {
            let result = JobResult::Files {
                freed: 0,
                left: skipped.len(),
                removed: 0,
            };
            claim.settle(Outcome::Done, result, Vec::new());
        }
        let stayed: Vec<(String, String)> = skipped
            .iter()
            .map(|skipped| {
                (
                    rows::label(skipped.item.target()),
                    reasons::text(&skipped.reason),
                )
            })
            .collect();
        let labels: Vec<&str> = stayed.iter().map(|(label, _)| label.as_str()).collect();
        match requester {
            Requester::Auto(trigger) => {
                tracing::info!(?trigger, items = ?labels, "Auto clean up had nothing left to remove");
            }
            Requester::Desktop | Requester::Phone(_) => {
                tracing::info!(items = ?labels, "Clean up had nothing left to remove");
            }
        }
        drawer.summary = Some(Summary::new(
            Freed::default(),
            RunReport::default(),
            stayed,
            Vec::new(),
        ));
    }
}

/// The items `ids` name in the scan's order, each once.
fn by_id<'a>(
    ids: &[usize],
    item: impl Fn(usize) -> Option<&'a Item>,
) -> Result<Vec<Item>, PhoneRefusal> {
    if ids.is_empty() {
        return Err(PhoneRefusal::Empty);
    }
    if ids.len() > MAX_AUTO_ITEMS {
        return Err(PhoneRefusal::TooMany(ids.len()));
    }
    ids.iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|id| item(id).cloned().ok_or(PhoneRefusal::Unknown(id)))
        .collect()
}

/// Whether a pane is in `target` now. Stricter than the drawer's lines,
/// which [`open_for`] decides from the scan: a worktree's focus then is
/// not asked again, and a pane inside a home entry counts.
fn open_now(target: &Target, open: &[PathBuf]) -> bool {
    match target {
        Target::Home(entry) => inside(open, &entry.path),
        Target::Workspace(tree) => tree.path.as_deref().is_some_and(|path| inside(open, path)),
        // Pane folders of the run's device, as for a home entry.
        Target::Remote(RemoteItem::DevCache { path, .. }) => inside(open, Path::new(path)),
        // A build artifact counts while a pane is anywhere in its project,
        // not in a folder above it: a pane at home blocks no artifact.
        Target::BuildCache { .. }
        | Target::Cache(_)
        | Target::Container { .. }
        | Target::Image { .. }
        | Target::Prune(_)
        | Target::Remote(_)
        | Target::Running { .. }
        | Target::System(_)
        | Target::Volume { .. } => open_for(target, open),
    }
}

/// What a phone is told for an item its request may no longer remove.
fn refusal(item: &Item) -> PhoneRefusal {
    let label = rows::label(item.target());
    match item.target() {
        Target::Workspace(_) => PhoneRefusal::Workspace(label),
        _ => PhoneRefusal::Open(label),
    }
}
