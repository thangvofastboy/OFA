//! A fresh, cancellable preflight owned by one close dialog. Unknown status
//! requires the same explicit consent as work that has not been published.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

use gpui::App;
use herdr_client::protocol::{ClientShellSnapshot, ClientShellWorktree};

use super::workspace::WorkspaceTarget;
use crate::i18n::{tr, trk};

#[derive(Clone, Debug, PartialEq, Eq)]
struct Checkout {
    id: String,
    worktree: Option<ClientShellWorktree>,
    branch: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closing_waits_for_the_check_and_then_needs_only_the_confirm_button() {
        let snapshot = crate::sidebar::layout_tests::snapshot(7);
        let target = WorkspaceTarget::new(&snapshot, &snapshot.workspaces[3]);
        let mut check = CloseCheck::fixture(&snapshot, &target, None);
        assert!(!check.ready(), "nothing closes while the check runs");
        for report in [
            Report {
                dirty: true,
                ..Report::default()
            },
            Report {
                unpushed: true,
                ..Report::default()
            },
            Report {
                unknown: true,
                ..Report::default()
            },
            Report::default(),
        ] {
            check.report = Some(report);
            assert!(check.ready(), "no text has to be typed");
        }
    }

    #[test]
    fn changed_sibling_checkout_invalidates_group_consent() {
        let mut snapshot = crate::sidebar::layout_tests::snapshot(7);
        let target = WorkspaceTarget::new(&snapshot, &snapshot.workspaces[3]);
        let check = CloseCheck::fixture(&snapshot, &target, Some(Report::default()));
        assert!(check.current(&snapshot, &target));
        snapshot.workspaces[4].branch = Some("replacement".into());
        assert!(!check.current(&snapshot, &target));
    }

    #[test]
    fn disconnected_worker_reports_unknown_status_and_drop_cancels() {
        let snapshot = crate::sidebar::layout_tests::snapshot(7);
        let target = WorkspaceTarget::new(&snapshot, &snapshot.workspaces[3]);
        let mut check = CloseCheck::fixture(&snapshot, &target, None);
        assert!(check.poll());
        assert!(check.report.as_ref().is_some_and(|report| report.unknown));
        assert!(check.ready());
        let cancelled = check.cancelled.clone();
        drop(check);
        assert!(cancelled.load(Ordering::Relaxed));
    }
}

pub(super) const CHECKING: &str = trk("Checking for uncommitted files and unpushed commits...");

#[derive(Default)]
pub(super) struct Report {
    pub dirty: bool,
    pub unpushed: bool,
    pub unknown: bool,
}

impl Report {
    pub fn needs_consent(&self) -> bool {
        self.dirty || self.unpushed || self.unknown
    }
}

pub(super) struct CloseCheck {
    checkouts: Vec<Checkout>,
    receiver: mpsc::Receiver<Report>,
    cancelled: Arc<AtomicBool>,
    pub report: Option<Report>,
}

impl Drop for CloseCheck {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}

fn checkouts(snapshot: &ClientShellSnapshot, target: &WorkspaceTarget) -> Vec<Checkout> {
    snapshot
        .workspaces
        .iter()
        .filter(|workspace| target.close_members.contains(&workspace.workspace_id))
        .map(|workspace| Checkout {
            id: workspace.workspace_id.clone(),
            worktree: workspace.worktree.clone(),
            branch: workspace.branch.clone(),
        })
        .collect()
}

impl CloseCheck {
    #[cfg(test)]
    pub(super) fn fixture(
        snapshot: &ClientShellSnapshot,
        target: &WorkspaceTarget,
        report: Option<Report>,
    ) -> Self {
        let (_, receiver) = mpsc::sync_channel(1);
        Self {
            checkouts: checkouts(snapshot, target),
            receiver,
            cancelled: Arc::new(AtomicBool::new(false)),
            report,
        }
    }

    pub fn start(
        snapshot: &ClientShellSnapshot,
        target: &WorkspaceTarget,
        local: bool,
        cx: &App,
    ) -> Self {
        let checkouts = checkouts(snapshot, target);
        let inputs: Vec<_> = checkouts
            .iter()
            .take(128)
            .map(|checkout| {
                crate::pull_request::repository_input(
                    checkout.worktree.as_ref(),
                    checkout.branch.as_deref(),
                )
            })
            .collect();
        let unknown = checkouts.len() > 128;
        let (sender, receiver) = mpsc::sync_channel(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let deadline = Instant::now() + Duration::from_secs(15);
        let executor = cx.background_executor();
        // One task per checkout, so a slow repository does not hold up the
        // others. Each task holds a sender, so the collector below ends once
        // every task has finished or been cancelled.
        let (statuses, collected) = mpsc::channel();
        for input in inputs {
            let statuses = statuses.clone();
            let cancellation = cancelled.clone();
            executor
                .spawn(async move {
                    if cancellation.load(Ordering::Relaxed) {
                        return;
                    }
                    let status = input.and_then(|input| {
                        if !local {
                            return Err(crate::Error::PrUntrustedEndpoint);
                        }
                        crate::git::close_status(&input, deadline, &|| {
                            cancellation.load(Ordering::Relaxed)
                        })
                    });
                    let _ = statuses.send(status);
                })
                .detach();
        }
        drop(statuses);
        executor
            .spawn(async move {
                let mut report = Report {
                    unknown,
                    ..Report::default()
                };
                for status in collected {
                    match status {
                        Ok((dirty, unpushed)) => {
                            report.dirty |= dirty;
                            report.unpushed |= unpushed;
                        }
                        Err(_) => report.unknown = true,
                    }
                }
                let _ = sender.send(report);
            })
            .detach();
        Self {
            checkouts,
            receiver,
            cancelled,
            report: None,
        }
    }

    pub fn poll(&mut self) -> bool {
        if self.report.is_some() {
            return false;
        }
        match self.receiver.try_recv() {
            Ok(report) => self.report = Some(report),
            Err(mpsc::TryRecvError::Empty) => return false,
            Err(mpsc::TryRecvError::Disconnected) => {
                self.report = Some(Report {
                    unknown: true,
                    ..Report::default()
                })
            }
        }
        true
    }

    pub fn current(&self, snapshot: &ClientShellSnapshot, target: &WorkspaceTarget) -> bool {
        self.checkouts == checkouts(snapshot, target)
    }

    /// Whether the close may go without the dialog once
    /// `confirm_close_workspace` is off: the check finished without finding
    /// uncommitted files or unpushed commits. Unverifiable status does not
    /// hold it, since a workspace outside a Herdr worktree is never
    /// verifiable and turning confirmation off asked not to be stopped.
    pub fn skippable(&self, confirm: bool) -> bool {
        !confirm
            && self
                .report
                .as_ref()
                .is_some_and(|report| !report.dirty && !report.unpushed)
    }

    /// The dialog's Git line. It warns while the close needs the user's
    /// confirmation, which is pressing Close.
    pub fn status(&self, confirm: bool) -> String {
        let Some(report) = &self.report else {
            return tr(CHECKING).to_owned();
        };
        let mut warnings = Vec::new();
        if report.dirty {
            warnings.push(tr("Uncommitted files are present."));
        }
        if report.unpushed {
            warnings.push(tr("Unpushed commits are present."));
        }
        if report.unknown {
            warnings.push(tr("Git status could not be verified for every checkout."));
        }
        if !report.needs_consent() {
            warnings.push(tr(
                "No uncommitted files or unpushed commits found (using local remote-tracking refs).",
            ));
        } else if !self.skippable(confirm) {
            warnings.push(tr(
                "Press Close to close anyway, or Cancel to keep working.",
            ));
        }
        warnings.join(" ")
    }

    /// Stops waiting for Git: the check is cancelled and every checkout
    /// counts as unverified, so the close goes now and the dialog's warning
    /// still says the status was not checked.
    pub fn force(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
        self.report = Some(Report {
            unknown: true,
            ..Report::default()
        });
    }

    /// Whether the check has finished, so the user's press of Close may
    /// send the close, whatever it found: the dialog's warning names it.
    pub fn ready(&self) -> bool {
        self.report.is_some()
    }
}
