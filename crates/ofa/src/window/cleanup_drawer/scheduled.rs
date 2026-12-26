//! A scheduled clean up's own entry point, apart from the drawer's: the
//! housekeeping loop starts it once [`crate::housekeeping::schedule`] has
//! begun a due job. It scans endpoint 0 when that is this machine's
//! verified daemon, whatever the window shows, in a hidden drawer that
//! takes no focus and closes no other drawer. It never replaces a drawer
//! that shows, runs or counts down; a hidden idle one is replaced, keeping
//! what its last removal did.
//!
//! From the scan on it is the automatic run of `auto`: the pick under the
//! schedule scope, `auto::plan`, a countdown its dry-run notice announces,
//! the consent record read again at its end, revalidation, and the
//! removal, which records the run. Nothing in an open checkout goes: a
//! pane in any local window counts, not only in the run's own.
//!
//! Replacing a hidden idle drawer loses no ticks a person made: putting
//! away a drawer that runs nothing drops it, so a hidden idle one is
//! either a scan that finished unseen, ticked only by default, or a stale
//! listing whose ticks a removal already spent.
use super::{HerdrWindow, SCAN, ScanOrigin, Scanned, Snapshot, phone::pane_cwds};
use crate::{
    background_run::{Job, Slot},
    cleanup::{self, Step},
    housekeeping::{Trigger, run::Phase, state::SkipReason},
    pull_request::Origin,
};
use gpui::{App, Context, Window, WindowId};
use std::path::PathBuf;

/// Why a window did not start a scheduled clean up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum Refused {
    // keep-sorted start
    #[error("a clean up runs or counts down")]
    Busy,
    #[error("the Clean up drawer shows")]
    DrawerOpen,
    #[error("endpoint 0 is not this machine's verified daemon")]
    NoLocalPeer,
    // keep-sorted end
}

impl From<Refused> for SkipReason {
    fn from(refused: Refused) -> Self {
        match refused {
            Refused::Busy => Self::Busy,
            Refused::DrawerOpen => Self::DrawerOpen,
            Refused::NoLocalPeer => Self::NoLocalPeer,
        }
    }
}

/// Starts a scheduled clean up in the first window, in the order the phone
/// uses (the active one first, so its toast lands where the person looks),
/// whose endpoint 0 is this machine's verified daemon. Why none did, as
/// the schedule records a skip.
pub(crate) fn start_scheduled_cleanup(cx: &mut App) -> Result<(), SkipReason> {
    for handle in crate::autopilot::windows(cx) {
        let started = handle.update(cx, |view, window, cx| {
            view.start_auto_cleanup(Trigger::Schedule, window, cx)
        });
        match started {
            Ok(Ok(())) => return Ok(()),
            Ok(Err(Refused::NoLocalPeer)) | Err(_) => {}
            Ok(Err(refused)) => return Err(refused.into()),
        }
    }
    Err(SkipReason::NoLocalPeer)
}

/// The pane directories of every other window's local sessions: a
/// checkout open there is open for a run in `own` too. Reads only
/// prepared snapshots.
pub(super) fn other_local_cwds(own: WindowId, cx: &App) -> Vec<PathBuf> {
    let mut cwds = Vec::new();
    for handle in crate::autopilot::windows(cx) {
        if handle.window_id() == own {
            continue;
        }
        let Ok(view) = handle.read(cx) else {
            continue;
        };
        for index in 0..view.endpoints.len() {
            if view.endpoint_origin(index) != Some(Origin::Local) {
                continue;
            }
            if let Some(snapshot) = view.endpoint_snapshot(index) {
                cwds.extend(pane_cwds(snapshot));
            }
        }
    }
    cwds
}

impl HerdrWindow {
    /// Starts the automatic run `trigger` asks for on endpoint 0's device.
    pub(crate) fn start_auto_cleanup(
        &mut self,
        trigger: Trigger,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Refused> {
        let snapshot = self.endpoint_snapshot(0).ok_or(Refused::NoLocalPeer)?;
        let also_open = other_local_cwds(window.window_handle().window_id(), cx);
        let job = self.scan_job(snapshot, also_open);
        self.start_auto_cleanup_with(trigger, &SCAN, job, window, cx)?;
        // Beside the scan, never in it: a hung mount must not stall it.
        let space = Snapshot::start();
        if let Some(drawer) = &mut self.cleanup_drawer {
            drawer.scan_space = space.clone();
        }
        self.notify_when_read(space, window, cx);
        Ok(())
    }

    /// [`Self::start_auto_cleanup`] with the scan `job` under `slot`.
    pub(super) fn start_auto_cleanup_with(
        &mut self,
        trigger: Trigger,
        slot: &'static Slot,
        job: impl FnOnce(&Job<'_, Option<Step>>) -> cleanup::Result<Scanned> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), Refused> {
        let pin = self.local_pin().ok_or(Refused::NoLocalPeer)?;
        if let Some(drawer) = &self.cleanup_drawer {
            if drawer.visible {
                return Err(Refused::DrawerOpen);
            }
            if drawer.busy() || drawer.starting() {
                return Err(Refused::Busy);
            }
        }
        let claim = self
            .claim_cleanup_run_by(Phase::Scanning, Some(trigger), window)
            .ok_or(Refused::Busy)?;
        let mut drawer = self.scan_drawer(slot, job, claim, Some(pin), window, cx);
        if !drawer.busy() {
            // The scan could not start; its claim, dropped, records that.
            return Err(Refused::Busy);
        }
        drawer.origin = ScanOrigin::Schedule;
        drawer.visible = false;
        tracing::info!("Scheduled clean up scans");
        self.place_cleanup_drawer(drawer, cx);
        Ok(())
    }

    /// The pin of endpoint 0 while it is connected and this machine's
    /// verified local daemon.
    fn local_pin(&self) -> Option<cleanup::RunPin> {
        Some(cleanup::RunPin {
            boot_id: self.endpoint_snapshot(0)?.boot_id.clone(),
            endpoint_id: self.endpoints.first()?.id.clone(),
            origin: self
                .endpoint_origin(0)
                .filter(|origin| *origin == Origin::Local)?,
        })
    }
}
