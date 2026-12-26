//! "Delete automatically after a scan" (`[cleanup] auto_after_scan`): once a
//! scan the person at the computer started is done, and only while the
//! drawer shows it, the AI picks what an automatic run may delete, the caps
//! cut that down, and a countdown with Cancel and "Review instead" runs
//! before the removal. It acts only while the scope is on in the config and
//! armed in the consent record, which is read off the UI thread.
//!
//! The scan's claim is held through the pick, so no other run starts in
//! between; the countdown then claims as the automatic run. Closing the
//! drawer, or another drawer taking its place, cancels the countdown: a
//! person who opened the drawer only to look gets nothing deleted. So do
//! the setting turning off, a config that fails to load, and a consent
//! record that is withdrawn or unreadable when the countdown ends.
use super::{
    CleanupDrawer, HerdrWindow, Scan,
    ai::AiPickState,
    phone::window_id,
    removal::{Removal, Requester},
    revalidate::Refusal,
};
use crate::{
    cleanup::{
        AiCandidate, AiPickResult, ScanRef,
        auto::{self, Allowance, Limits, MAX_AUTO_ITEMS},
    },
    config::AutoScopes,
    housekeeping::{
        Trigger,
        run::RunClaim,
        state::{Found, Read},
    },
    i18n::{tr, trf},
};
use gpui::{AsyncWindowContext, Context, Task, WeakEntity, Window};

/// Bytes in one GiB, the unit of `auto_max_gib`.
const GIB: u64 = 1 << 30;

/// Who started a scan; only [`ScanOrigin::User`]'s may delete on its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ScanOrigin {
    // keep-sorted start
    /// `ofa cleanup open`.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket opens
    Control,
    /// A paired phone opened the drawer.
    Phone,
    /// The app scanned again by itself: after a removal, or a listing a
    /// removal outdated while hidden.
    Rescan,
    /// The person at the computer: the right bar or Scan again.
    User,
    // keep-sorted end
}

/// What the pick hands back: None when the scope does not act.
type Picked = Option<(Vec<AiCandidate>, AiPickResult)>;

/// Why an automatic run after a scan did not go ahead, told in the drawer.
#[derive(Debug)]
pub(super) enum AutoNote {
    // keep-sorted start
    /// A config reload failed during the countdown, so the setting is
    /// not known to be on.
    ConfigUnread,
    /// The consent record could not be read when the countdown ended.
    ConsentUnread,
    /// The person ticked lines by hand while the AI picked.
    HandPicked,
    /// The consent record no longer arms it when the countdown ended.
    NotArmed,
    NotStarted(Refusal),
    /// The pick, after the caps, left nothing.
    NothingSafe,
    /// Turned off in Settings during the countdown.
    TurnedOff,
    // keep-sorted end
}

impl AutoNote {
    pub(super) fn text(&self) -> String {
        match self {
            Self::ConfigUnread => {
                tr("Automatic clean up stopped: the config could not be loaded").to_owned()
            }
            Self::ConsentUnread => {
                tr("Automatic clean up stopped: its confirmation could not be read").to_owned()
            }
            Self::HandPicked => {
                tr("Not deleting automatically: you are choosing by hand").to_owned()
            }
            Self::NotArmed => {
                tr("Automatic clean up stopped: it is no longer confirmed in Settings").to_owned()
            }
            Self::NotStarted(refusal) => trf("Automatic clean up did not start: {}", &[refusal]),
            Self::NothingSafe => tr("Nothing safe to delete automatically").to_owned(),
            Self::TurnedOff => {
                tr("Automatic clean up stopped: it was turned off in Settings").to_owned()
            }
        }
    }

    /// Something went wrong, rather than nothing to do.
    pub(super) fn is_problem(&self) -> bool {
        !matches!(self, Self::HandPicked | Self::NothingSafe)
    }
}

/// What the consent record says of after-scan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Consent {
    Active,
    Inactive,
    /// Another version's, broken, or not readable now: never consent.
    Unread,
}

/// The consent record as it is now. Blocking: call it off the UI thread.
#[cfg(not(test))]
fn record() -> Read {
    crate::housekeeping::state::read().unwrap_or_else(|error| {
        tracing::warn!(%error, "Automatic clean up state unreadable");
        Read {
            found: Found::Unreadable,
            state: Default::default(),
        }
    })
}

// Under test the record is what the test sets, on its own thread: none
// unless set, so no other test's scan ever deletes on its own.
#[cfg(test)]
thread_local! {
    pub(super) static CONSENT: std::cell::RefCell<Option<Read>> =
        const { std::cell::RefCell::new(None) };
    /// How long the pick takes, so a test can act while it runs.
    pub(super) static PICK_DELAY: std::cell::Cell<Option<std::time::Duration>> =
        const { std::cell::Cell::new(None) };
}

#[cfg(test)]
fn record() -> Read {
    CONSENT.with(|consent| {
        consent.borrow().clone().unwrap_or(Read {
            found: Found::Missing,
            state: Default::default(),
        })
    })
}

/// Whether the record arms `scopes`' after-scan now. Blocking.
fn consent(scopes: AutoScopes) -> Consent {
    let read = record();
    match read.found {
        Found::Bad | Found::OtherVersion | Found::Unreadable => Consent::Unread,
        Found::Missing | Found::Ok if read.state.active(scopes).after_scan => Consent::Active,
        Found::Missing | Found::Ok => Consent::Inactive,
    }
}

/// What the AI picks of `candidates`, once the record says `scopes`'
/// after-scan acts; the caps come after. Blocking.
fn pick(scopes: AutoScopes, candidates: Vec<AiCandidate>, model: Option<String>) -> Picked {
    if consent(scopes) != Consent::Active {
        return None;
    }
    let pick = crate::cleanup::ai_pick::pick(&candidates, false, model.as_deref());
    Some((candidates, pick))
}

impl CleanupDrawer {
    /// An automatic run after this drawer's scan counts down.
    pub(super) fn after_scan_pending(&self) -> bool {
        matches!(
            &self.removal,
            Some(Removal::Pending(pending))
                if pending.requester == Requester::Auto(Trigger::AfterScan)
        )
    }

    /// Lets the scan's claim go, unless a removal took it over.
    fn release_auto_claim(&mut self) {
        if self.removal.is_none() {
            self.claim = None;
        }
    }
}

impl HerdrWindow {
    /// The drawer's scan is done, `claim` its run's: picks what to delete
    /// automatically when every condition holds, else lets the claim go.
    pub(super) fn auto_after_scan(
        &mut self,
        claim: Option<RunClaim>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let scopes = self.config.cleanup.auto_scopes();
        let company = crate::company::active(cx);
        let model = company
            .assistant
            .enabled
            .then(|| company.assistant.model().to_owned());
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        let (Some(claim), true, Scan::Done(listing), Some(scan_id)) =
            (claim, scopes.after_scan, &drawer.scan, drawer.scan_id)
        else {
            return;
        };
        if drawer.origin != ScanOrigin::User
            || !drawer.visible
            || drawer.removal.is_some()
            || drawer.confirming
        {
            return;
        }
        let candidates = listing.ai_candidates(None, Allowance::Auto);
        // Ticks the person makes while the AI picks are theirs to keep.
        let ticks = listing.ticks();
        drawer.claim = Some(claim);
        drawer.ai_pick = Some(AiPickState::Running);
        #[cfg(test)]
        let (executor, delay) = (
            cx.background_executor().clone(),
            PICK_DELAY.with(std::cell::Cell::get),
        );
        let picked = cx.background_executor().spawn(async move {
            #[cfg(test)]
            if let Some(delay) = delay {
                executor.timer(delay).await;
            }
            pick(scopes, candidates, model)
        });
        let task = cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let picked = picked.await;
                let _ = this.update_in(cx, |this, window, cx| {
                    this.apply_auto_pick(scan_id, &ticks, picked, window, cx);
                });
            },
        );
        drawer._auto_task = Some(task);
        cx.notify();
    }

    /// The pick for scan `scan_id` came back: ticks what the caps let
    /// through and counts down, or says why not. `ticks` are the lines
    /// ticked when the scan ended.
    fn apply_auto_pick(
        &mut self,
        scan_id: u64,
        ticks: &[usize],
        picked: Picked,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let max_bytes = self.config.cleanup.auto_max_gib.saturating_mul(GIB);
        // Turned off in Settings while the AI picked.
        let still_on = self.config.cleanup.auto_after_scan;
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        // The task is the caller: let it finish, never drop it mid-poll.
        if let Some(task) = drawer._auto_task.take() {
            task.detach();
        }
        if matches!(drawer.ai_pick, Some(AiPickState::Running)) {
            drawer.ai_pick = None;
        }
        let current = still_on
            && drawer.scan_id == Some(scan_id)
            && drawer.visible
            && drawer.removal.is_none()
            && !drawer.confirming;
        let (true, Some((candidates, pick)), Scan::Done(listing)) =
            (current, picked, &mut drawer.scan)
        else {
            drawer.release_auto_claim();
            return cx.notify();
        };
        if listing.ticks() != ticks {
            drawer.auto_note = Some(AutoNote::HandPicked);
            drawer.release_auto_claim();
            tracing::info!("Auto clean up after a scan skipped: lines were ticked by hand");
            return cx.notify();
        }
        let limits = Limits {
            max_bytes,
            max_items: MAX_AUTO_ITEMS,
        };
        let plan = auto::plan(listing.items(), &candidates, &pick, limits);
        if plan.ids.is_empty() {
            drawer.auto_note = Some(AutoNote::NothingSafe);
            drawer.release_auto_claim();
            tracing::info!("Auto clean up after a scan found nothing safe to delete");
            return cx.notify();
        }
        tracing::info!(
            items = plan.ids.len(),
            bytes = plan.bytes,
            over_cap = plan.over_cap,
            "Auto clean up after a scan picked"
        );
        listing.apply_ticks(&plan.ids);
        let mut indices = plan.ids.clone();
        indices.sort_unstable();
        drawer.ai_pick = Some(AiPickState::Done(AiPickResult { indices, ..pick }));
        // The countdown claims again as the automatic run, in this same
        // update, so nothing can start in between.
        drawer.claim = None;
        let scan = ScanRef {
            id: scan_id,
            window: window_id(window),
        };
        if let Err(refusal) = self.start_auto_countdown(scan, plan.ids, window, cx) {
            // What the AI ticked is not left looking as if it will go.
            self.clear_cleanup_ticks(cx);
            if let Some(drawer) = &mut self.cleanup_drawer {
                drawer.auto_note = Some(AutoNote::NotStarted(refusal));
            }
        }
        cx.notify();
    }

    #[cfg(not(test))]
    fn start_auto_countdown(
        &mut self,
        scan: ScanRef,
        ids: Vec<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<u64, Refusal> {
        self.start_cleanup_countdown(
            Requester::Auto(Trigger::AfterScan),
            scan,
            ids,
            &super::SCAN,
            super::removal::run_removal,
            super::removal::Wire::LIVE,
            window,
            cx,
        )
    }

    /// Under test, the removal a test set in [`AUTO_REMOVAL`]; none set,
    /// nothing starts.
    #[cfg(test)]
    fn start_auto_countdown(
        &mut self,
        scan: ScanRef,
        ids: Vec<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<u64, Refusal> {
        let Some((slot, run)) = AUTO_REMOVAL.with(|removal| removal.borrow_mut().take()) else {
            return Err(crate::cleanup::PhoneRefusal::NotStarted.into());
        };
        self.start_cleanup_countdown(
            Requester::Auto(Trigger::AfterScan),
            scan,
            ids,
            slot,
            run,
            super::removal::Wire::LIVE,
            window,
            cx,
        )
    }

    /// The countdown's Cancel, or "Review instead" when `review`: both stop
    /// it; Cancel also clears what the AI ticked.
    pub(super) fn cancel_auto_cleanup(&mut self, review: bool, cx: &mut Context<Self>) {
        let after_scan = self
            .cleanup_drawer
            .as_ref()
            .is_some_and(CleanupDrawer::after_scan_pending);
        self.cancel_phone_cleanup(cx);
        if after_scan && !review {
            self.clear_cleanup_ticks(cx);
        }
    }

    /// The window's config was read again, `loaded` unless that failed: a
    /// countdown after a scan stops when the setting is off, or no longer
    /// known to be on.
    pub(crate) fn auto_cleanup_config_changed(&mut self, loaded: bool, cx: &mut Context<Self>) {
        if !loaded {
            self.stop_after_scan(AutoNote::ConfigUnread, false, cx);
        } else if !self.config.cleanup.auto_after_scan {
            self.stop_after_scan(AutoNote::TurnedOff, false, cx);
        }
    }

    /// Stops a countdown after a scan, telling `note`, and records it
    /// cancelled. `from_countdown` when its own task asks, which must
    /// finish rather than be dropped mid-poll.
    pub(super) fn stop_after_scan(
        &mut self,
        note: AutoNote,
        from_countdown: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        if !drawer.after_scan_pending() {
            return;
        }
        if let Some(Removal::Pending(pending)) = drawer.removal.take()
            && from_countdown
        {
            pending.let_finish();
        }
        drawer.claim = None;
        tracing::info!(?note, "Auto clean up after a scan stopped");
        drawer.auto_note = Some(note);
        cx.notify();
    }

    /// The countdown after a scan ran out: reads the consent record again,
    /// off the UI thread. None for any other countdown.
    pub(super) fn recheck_after_scan(&self, cx: &mut Context<Self>) -> Option<Task<Consent>> {
        let pending = self
            .cleanup_drawer
            .as_ref()
            .is_some_and(CleanupDrawer::after_scan_pending);
        let scopes = self.config.cleanup.auto_scopes();
        pending.then(|| {
            cx.background_executor()
                .spawn(async move { consent(scopes) })
        })
    }

    /// What the record said at the countdown's end: whether it may go on.
    /// Its own task asks, so a stop lets that task finish.
    pub(super) fn after_scan_consented(
        &mut self,
        consent: Consent,
        cx: &mut Context<Self>,
    ) -> bool {
        let note = match consent {
            Consent::Active => return true,
            Consent::Inactive => AutoNote::NotArmed,
            Consent::Unread => AutoNote::ConsentUnread,
        };
        self.stop_after_scan(note, true, cx);
        false
    }
}

/// What an automatic run under test removes with, and under which slot.
#[cfg(test)]
pub(super) type TestRemoval = (
    &'static crate::background_run::Slot,
    Box<
        dyn FnOnce(
                crate::cleanup::Selection,
                &crate::background_run::Job<'_, Option<crate::cleanup::RemoveProgress>>,
            ) -> crate::cleanup::Outcome
            + Send,
    >,
);

#[cfg(test)]
thread_local! {
    pub(super) static AUTO_REMOVAL: std::cell::RefCell<Option<TestRemoval>> =
        const { std::cell::RefCell::new(None) };
}
