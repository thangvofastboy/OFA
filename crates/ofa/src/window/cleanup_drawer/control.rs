//! What the command line asks of the drawer: open it, and read its state.
//! Reading never scans, opens, or changes anything; opening never touches a
//! drawer that is already open.
use super::{
    CleanupDrawer, Failure, HerdrWindow, Scan, ScanOrigin,
    removal::{Removal, Requester, Summary},
};
use crate::cleanup::{
    FailureKind, GroupFreed, ItemRef, MAX_STAYED, MountChange, RemovalStage, Removed, RunSummary,
    SpaceChange, StartedBy, State, Stayed, THIS_COMPUTER, clip,
};
use crate::housekeeping::schedule::Facts;
use crate::pull_request::Origin;
use gpui::{Context, Window};
use std::sync::PoisonError;

impl HerdrWindow {
    /// Opens the drawer for `origin`, which scans, and tells whether one was
    /// open already. An open drawer is left exactly as it is: showing a new
    /// one would drop the old one's cancel handles and stop its scan or
    /// removal. A hidden one shows again and counts as opened, not as open
    /// already.
    pub(crate) fn control_open_cleanup(
        &mut self,
        origin: ScanOrigin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.shown_cleanup_drawer().is_some() {
            return true;
        }
        self.open_cleanup_drawer(origin, window, cx);
        false
    }

    /// What the scheduler reads of this window: its drawer, and whether its
    /// first endpoint is this machine's verified daemon.
    pub(crate) fn housekeeping_facts(&self) -> Facts {
        let drawer = self.cleanup_drawer.as_ref();
        Facts {
            busy: false,
            countdown: drawer.is_some_and(CleanupDrawer::starting),
            drawer_open: self.shown_cleanup_drawer().is_some(),
            local_peer: self.endpoint_origin(0) == Some(Origin::Local),
        }
    }

    /// The SSH target of the device the drawer's scan ran on, clipped; None
    /// for this machine or without a drawer. Read from the drawer's pin, not
    /// from the endpoint the window shows now.
    pub(crate) fn control_cleanup_host(&self) -> Option<String> {
        match &self.cleanup_drawer.as_ref()?.pin.as_ref()?.origin {
            Origin::Ssh(target) => Some(clip(target)),
            Origin::Local => None,
        }
    }

    /// The drawer's state now.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(crate) fn control_cleanup_state(&self) -> State {
        match &self.cleanup_drawer {
            None => State::Closed,
            Some(drawer) => drawer.state(),
        }
    }
}

impl Failure {
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    fn kind(&self) -> FailureKind {
        match self {
            Self::Busy | Self::Claimed(_) => FailureKind::Busy,
            Self::NotLocal => FailureKind::NotLocal,
            Self::RemovalBusy => FailureKind::RemovalBusy,
            Self::RemovalStopped => FailureKind::RemovalStopped,
            Self::Scan(_) => FailureKind::ScanFailed,
            Self::Spawn(_) => FailureKind::SpawnFailed,
            Self::Stopped => FailureKind::Stopped,
        }
    }

    /// The failure's own words, where it has some.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    fn message(&self) -> Option<String> {
        let text = match self {
            Self::Scan(error) => error.to_string(),
            Self::Spawn(error) => error.to_string(),
            _ => return None,
        };
        Some(clip(&text))
    }
}

impl Summary {
    /// `changes` is the run's free space, once both reads are in.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    fn removed(&self, changes: Option<Vec<MountChange>>) -> Removed {
        Removed {
            at_least: self.freed.at_least,
            freed: crate::cleanup::Size {
                bytes: self.freed.bytes,
                exact: self.freed.exact(),
            },
            pending: self.requested.len(),
            report: Some(self.run_summary(changes)),
            skipped: self.skipped.len(),
            up_to: self.freed.up_to,
        }
    }

    /// What the run did, bounded, as the phone and the command line read it.
    pub(super) fn run_summary(&self, changes: Option<Vec<MountChange>>) -> RunSummary {
        // Unconfirmed items first: the one cap bounds both lists.
        let stayed_room = MAX_STAYED.saturating_sub(self.unconfirmed.len());
        RunSummary {
            freed: self
                .by_group
                .iter()
                .map(|(group, freed)| GroupFreed {
                    group,
                    size: crate::cleanup::Size {
                        bytes: freed.bytes,
                        exact: freed.exact(),
                    },
                })
                .collect(),
            more_skipped: self.stayed.len().saturating_sub(stayed_room),
            more_unconfirmed: self.unconfirmed.len().saturating_sub(MAX_STAYED),
            skipped: stayed(&self.stayed, stayed_room),
            space: changes
                .unwrap_or_default()
                .iter()
                .map(|change| SpaceChange {
                    after: change.after,
                    before: change.before,
                    mount: clip(&change.mount.mount_point.display().to_string()),
                })
                .collect(),
            unconfirmed: stayed(&self.unconfirmed, MAX_STAYED),
        }
    }
}

/// The first `room` of `items`, clipped.
fn stayed(items: &[(String, String)], room: usize) -> Vec<Stayed> {
    items
        .iter()
        .take(room)
        .map(|(name, reason)| Stayed {
            name: clip(name),
            reason: clip(reason),
        })
        .collect()
}

impl CleanupDrawer {
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(super) fn state(&self) -> State {
        if let Some(removal) = &self.removal {
            return match removal {
                Removal::Pending(pending) => {
                    let (device, requested_by) = match &pending.requester {
                        Requester::Auto(_) => (THIS_COMPUTER.to_owned(), StartedBy::Auto),
                        Requester::Desktop => (THIS_COMPUTER.to_owned(), StartedBy::Desktop),
                        Requester::Phone(device) => (device.clone(), StartedBy::Phone),
                    };
                    State::Starting {
                        device,
                        requested_by,
                        starts_in: pending.starts_in,
                    }
                }
                Removal::Running { progress, .. } => {
                    let step = progress
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .clone();
                    State::Removing {
                        command: step
                            .as_ref()
                            .and_then(|step| step.command.as_deref())
                            .map(clip),
                        current: step.as_ref().map(|step| ItemRef::from(step.item.target())),
                        done: step.as_ref().map_or(0, |step| step.done),
                        stage: RemovalStage::Items,
                        total: step.as_ref().map_or(0, |step| step.total),
                    }
                }
                Removal::Worktrees(stage) => stage.state(),
            };
        }
        match &self.scan {
            Scan::Running { progress, .. } => State::Scanning {
                step: *progress.lock().unwrap_or_else(PoisonError::into_inner),
            },
            Scan::Failed(failure) => State::Failed {
                message: failure.message(),
                reason: failure.kind(),
            },
            Scan::Done(listing) => State::Report {
                last_removal: self
                    .summary
                    .as_ref()
                    .map(|summary| Box::new(summary.removed(self.run_space.changes()))),
                report: Box::new(listing.overview().clone()),
            },
        }
    }
}

/// Drawers in each state, for tests of what reads and opens them. Each
/// returns the flag that goes up if the drawer's work is cancelled.
#[cfg(test)]
#[cfg_attr(not(unix), allow(dead_code))] // used by unix-only tests
impl HerdrWindow {
    pub(crate) fn seed_cleanup_report(
        &mut self,
        report: &crate::cleanup::Report,
        open: &[std::path::PathBuf],
    ) {
        self.cleanup_drawer = Some(CleanupDrawer::new(
            Scan::Done(Box::new(super::pick::Listing::new(report, open))),
            None,
        ));
    }

    /// Pins the drawer to `origin`, as a scan of that endpoint does.
    pub(crate) fn seed_cleanup_pin(&mut self, origin: Origin) {
        if let Some(drawer) = &mut self.cleanup_drawer {
            drawer.pin = Some(crate::cleanup::RunPin {
                boot_id: "boot".into(),
                endpoint_id: "endpoint".into(),
                origin,
            });
        }
    }

    pub(crate) fn seed_cleanup_failed(&mut self) {
        self.cleanup_drawer = Some(CleanupDrawer::failed(Failure::Busy));
    }

    /// A failed drawer shown as the real one is: with its own focus.
    pub(crate) fn show_cleanup_failed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.show_cleanup_drawer(CleanupDrawer::failed(Failure::Busy), window, cx);
    }

    pub(crate) fn seed_cleanup_scanning(
        &mut self,
    ) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let scan = Scan::Running {
            progress: std::sync::Arc::default(),
            _cancel: super::Canceller(flag.clone()),
        };
        self.cleanup_drawer = Some(CleanupDrawer::new(scan, None));
        flag
    }

    /// A removal of items, over a finished scan of `report`.
    pub(crate) fn seed_cleanup_removing(
        &mut self,
        report: &crate::cleanup::Report,
    ) -> std::sync::Arc<std::sync::atomic::AtomicBool> {
        let flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.seed_cleanup_report(report, &[]);
        if let Some(drawer) = &mut self.cleanup_drawer {
            drawer.removal = Some(Removal::Running {
                progress: std::sync::Arc::default(),
                _cancel: super::Canceller(flag.clone()),
            });
        }
        flag
    }
}
