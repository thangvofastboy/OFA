//! The items to remove and the workspace worktrees set apart from them.

use super::{Changed, Error, Item, Reason, Requested, Skipped, Target};
use crate::{
    merged_cleanup::{self, Action, Candidate},
    pull_request::{Input, Origin, PullRequest},
};
use herdr_client::protocol::ClientShellSnapshot;
use std::{
    ops::Deref,
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// How long resolving a workspace's checkout again may take.
const CHECKOUT_DEADLINE: Duration = Duration::from_secs(15);

/// A workspace worktree to probe and then ask the daemon to remove, with
/// the candidate and the daemon boot it was selected under.
#[derive(Clone, Debug)]
pub(crate) struct WorkspaceJob {
    boot_id: String,
    candidate: Candidate,
    pub(super) item: Item,
}

impl WorkspaceJob {
    pub(crate) fn item(&self) -> &Item {
        &self.item
    }

    /// The workspace's ID under the boot it was selected in.
    pub(crate) fn workspace(&self) -> &str {
        &self.candidate.workspace
    }

    /// What this job becomes once the daemon was asked, as `request`, on
    /// the connection `connection` (selection epoch and generation).
    pub(crate) fn requested(&self, connection: (u64, u64), request: String) -> Requested {
        Requested {
            boot_id: self.boot_id.clone(),
            connection,
            item: self.item.clone(),
            request,
            workspace: self.candidate.workspace.clone(),
        }
    }
}

/// The items to remove. Built on the UI thread, where the snapshot and the
/// pull request cache are, then handed to [`remove`].
#[derive(Debug)]
pub(crate) struct Selection {
    pub(super) items: Vec<Item>,
    /// The device its scan ran on, which decides the remover.
    origin: Origin,
    /// What the SSH device's remover needs; without it that remover
    /// removes nothing.
    remote: Option<crate::cleanup::remote::Run>,
    pub(super) remember_polkit: bool,
    pub(super) skipped: Vec<Skipped>,
    pub(super) workspaces: Vec<WorkspaceJob>,
}

/// This machine's, until [`Selection::with_origin`] says otherwise. Either
/// way wrong refuses every item: each remover takes only its own device's.
impl Default for Selection {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            origin: Origin::Local,
            remote: None,
            remember_polkit: false,
            skipped: Vec::new(),
            workspaces: Vec::new(),
        }
    }
}

impl Selection {
    pub(crate) fn with_remember_polkit(mut self, remember: bool) -> Self {
        self.remember_polkit = remember;
        self
    }

    /// It removes on `origin`, the device its scan ran on.
    pub(crate) fn with_origin(mut self, origin: Origin) -> Self {
        self.origin = origin;
        self
    }

    pub(crate) fn origin(&self) -> &Origin {
        &self.origin
    }

    /// What a removal on the SSH device its scan ran on needs.
    pub(crate) fn with_remote(mut self, run: crate::cleanup::remote::Run) -> Self {
        self.remote = Some(run);
        self
    }

    /// The trigger its SSH device's removal runs under, None on this machine.
    #[cfg(test)]
    pub(crate) fn remote_trigger(&self) -> Option<crate::cleanup::RemoteTrigger> {
        self.remote.as_ref().map(|run| run.trigger)
    }

    /// The pane folders its SSH device's removal keeps out of.
    #[cfg(test)]
    pub(crate) fn remote_open(&self) -> Option<&[String]> {
        self.remote.as_ref().map(|run| run.open.as_slice())
    }

    pub(in crate::cleanup) fn take_remote(&mut self) -> Option<crate::cleanup::remote::Run> {
        self.remote.take()
    }

    /// Its items and what it skipped already, with each workspace worktree
    /// skipped for `reason`: for a removal that never sends one.
    pub(in crate::cleanup) fn without_workspaces(
        self,
        reason: impl Fn() -> Reason,
    ) -> (Vec<Item>, Vec<Skipped>) {
        let mut skipped = self.skipped;
        skipped.extend(self.workspaces.into_iter().map(|job| Skipped {
            item: job.item,
            reason: reason(),
        }));
        (self.items, skipped)
    }
    /// `snapshot` must be the local daemon's; `pull_request` reads the
    /// cache, as for `merged_cleanup::candidates`. A workspace whose merged
    /// pull request is not the scanned one is skipped now.
    pub(crate) fn new<R: Deref<Target = PullRequest>>(
        items: impl IntoIterator<Item = Item>,
        snapshot: &ClientShellSnapshot,
        pull_request: impl Fn(&Input) -> Option<R>,
    ) -> Self {
        let mut selection = Self::default();
        for item in items {
            let Target::Workspace(tree) = item.target() else {
                selection.items.push(item);
                continue;
            };
            let found = merged_cleanup::candidates(snapshot, &pull_request).find(|candidate| {
                candidate.workspace == tree.workspace && Some(candidate.number) == tree.number
            });
            match found {
                Some(candidate) => selection.workspaces.push(WorkspaceJob {
                    boot_id: snapshot.boot_id.clone(),
                    candidate,
                    item,
                }),
                None => selection.skipped.push(Skipped {
                    item,
                    reason: Reason::Changed(Changed::Workspace),
                }),
            }
        }
        selection
    }

    #[cfg(test)]
    pub(crate) fn remember_polkit(&self) -> bool {
        self.remember_polkit
    }

    #[cfg(test)]
    pub(crate) fn items(&self) -> &[Item] {
        &self.items
    }

    #[cfg(test)]
    pub(crate) fn skipped(&self) -> &[Skipped] {
        &self.skipped
    }

    #[cfg(test)]
    pub(crate) fn workspaces(&self) -> &[WorkspaceJob] {
        &self.workspaces
    }
}

/// A workspace job with what its probe found, for the window to decide and
/// send at once.
#[derive(Debug)]
pub(crate) struct Probed {
    pub(crate) job: WorkspaceJob,
    pub(crate) report: crate::Result<merged_cleanup::Report>,
    /// The workspace's input still resolves to the checkout the scan
    /// sized, compared as canonical paths.
    pub(crate) same_checkout: bool,
}

/// A workspace the window did not send, handed back with why. After
/// [`Reason::Busy`] it may be probed and sent again later.
#[derive(Debug)]
pub(crate) struct Refused {
    pub(crate) job: WorkspaceJob,
    pub(crate) reason: Reason,
}

/// Check `job`'s checkout with `merged_cleanup`'s probe, right before its
/// send: a result that waited behind another removal is stale, so probe
/// again rather than sending on it. Blocking: run off the UI thread.
pub(crate) fn probe_workspace(job: WorkspaceJob, cancelled: &AtomicBool) -> Probed {
    let report = merged_cleanup::probe(&job.candidate.input, cancelled);
    let same_checkout = same_checkout(&job, cancelled);
    Probed {
        job,
        report,
        same_checkout,
    }
}

/// Whether `job`'s input resolves now to the checkout the scan found. A
/// path that cannot be resolved is not the same one.
fn same_checkout(job: &WorkspaceJob, cancelled: &AtomicBool) -> bool {
    let Target::Workspace(tree) = job.item.target() else {
        return false;
    };
    let stop = || cancelled.load(Ordering::Relaxed);
    let now = crate::pull_request::local_checkout(
        &job.candidate.input,
        Instant::now() + CHECKOUT_DEADLINE,
        &stop,
    );
    let canonical = |path: &std::path::Path| std::fs::canonicalize(path).ok();
    match (tree.path.as_deref().and_then(canonical), now) {
        (Some(scanned), Ok(now)) => canonical(std::path::Path::new(&now)) == Some(scanned),
        _ => false,
    }
}

/// Decide a probed workspace again just before sending, against the live
/// `snapshot` and the candidate the live cache gives it now. Only
/// `merged_cleanup`'s `Remove` passes, so an archive script never does.
pub(crate) fn verdict(
    job: &WorkspaceJob,
    report: crate::Result<merged_cleanup::Report>,
    same_checkout: bool,
    snapshot: &ClientShellSnapshot,
    live: Option<&Candidate>,
) -> Result<Candidate, Reason> {
    if snapshot.boot_id != job.boot_id {
        return Err(Reason::Changed(Changed::Boot));
    }
    if !same_checkout || live != Some(&job.candidate) {
        return Err(Reason::Changed(Changed::Workspace));
    }
    let Some(workspace) = snapshot
        .workspaces
        .iter()
        .find(|workspace| workspace.workspace_id == job.candidate.workspace)
    else {
        return Err(Reason::Changed(Changed::Gone));
    };
    if snapshot.focused_workspace_id.as_deref() == Some(job.candidate.workspace.as_str()) {
        return Err(Reason::Focused);
    }
    let report = report.map_err(|error| Reason::Failed(Error::Probe(Box::new(error))))?;
    match merged_cleanup::decide(&job.candidate, &report, workspace, false) {
        Ok(Action::Remove) => Ok(job.candidate.clone()),
        // Never returned when not focused; refused rather than sent.
        Ok(Action::Ask) => Err(Reason::Focused),
        Err(skip) => Err(Reason::Kept(skip)),
    }
}
