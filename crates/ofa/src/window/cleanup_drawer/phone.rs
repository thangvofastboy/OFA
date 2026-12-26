//! A clean up a paired phone picks and confirms, which the computer runs
//! with nobody at it. The phone names lines of this drawer's finished scan;
//! the request is checked against every guard, waits
//! [`PHONE_DELAY_SECS`] with a banner and Cancel here, and is then checked
//! again in full before [`HerdrWindow::start_cleanup_from`] runs it. The
//! countdown lives in the drawer, so closing the drawer drops it; another
//! drawer only hides it.
pub(super) mod lines;
mod view;

use super::{
    CleanupDrawer, HerdrWindow,
    removal::{Removal, Requester, Wire, run_removal},
    rows,
};
use crate::{
    background_run::{Job, Slot},
    cleanup::{
        Item, Outcome, PHONE_DELAY_SECS, PhoneRefusal, PhoneRefused, PhoneRequest, PhoneView,
        RemoveProgress, ScanRef, Selection, Target, clip,
    },
    housekeeping::run::Phase,
    i18n::trf,
    notifications::Notice,
};
use gpui::{AsyncWindowContext, Context, Task, WeakEntity, Window};
use herdr_client::protocol::{ClientShellSnapshot, SemanticNotification, SemanticNotificationKind};
use std::{
    collections::VecDeque,
    path::PathBuf,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

/// How many refusals the drawer keeps.
const REFUSALS: usize = 20;
/// The longest device name shown or logged.
const DEVICE_CHARS: usize = 40;
/// The most labels an audit line keeps.
const AUDIT_LABELS: usize = 300;
/// How often a refusal may be written to the log.
const LOG_EVERY: Duration = Duration::from_secs(5);

/// The last scan id handed out, across every window. Under test each test
/// thread counts its own, so tests running side by side never see each
/// other's scans; a test's windows share its thread, as an app's do.
#[cfg(not(test))]
static SCAN_IDS: AtomicU64 = AtomicU64::new(0);
#[cfg(test)]
thread_local! {
    static SCAN_IDS: AtomicU64 = const { AtomicU64::new(0) };
}

fn scan_ids<T>(read: impl FnOnce(&AtomicU64) -> T) -> T {
    #[cfg(not(test))]
    {
        read(&SCAN_IDS)
    }
    #[cfg(test)]
    {
        SCAN_IDS.with(read)
    }
}

/// A new scan id, for a scan that just finished.
pub(super) fn next_scan_id() -> u64 {
    scan_ids(|ids| ids.fetch_add(1, Ordering::Relaxed) + 1)
}

/// The id of the scan that finished last in any window.
fn latest_scan_id() -> u64 {
    scan_ids(|ids| ids.load(Ordering::Relaxed))
}

/// The absolute directories `snapshot`'s panes are in, as the scan reads them.
fn pane_cwds(snapshot: &ClientShellSnapshot) -> Vec<PathBuf> {
    snapshot
        .panes
        .iter()
        .flat_map(|pane| [&pane.cwd, &pane.foreground_cwd])
        .flatten()
        .map(PathBuf::from)
        .filter(|cwd| cwd.is_absolute())
        .collect()
}

/// The window's id as a phone names it.
fn window_id(window: &Window) -> u64 {
    window.window_handle().window_id().as_u64()
}

/// A phone's name, which it chose: without control or direction
/// characters, and clipped.
fn device_name(device: &str) -> String {
    crate::notifications::safe_text(device, DEVICE_CHARS)
}

/// The notice that a clean up from `device` waits to start.
pub(super) fn phone_notice(device: &str, now: Instant) -> Notice {
    Notice::new(
        SemanticNotification {
            kind: SemanticNotificationKind::Custom,
            title: trf("Clean up from {}", &[&device]),
            body: Some(trf(
                "Starts in {} s. Cancel it in the Clean up drawer.",
                &[&PHONE_DELAY_SECS],
            )),
            sound: None,
            agent: None,
            workspace_id: None,
            tab_id: None,
            pane_id: None,
            position: None,
        },
        now,
    )
}

/// Local time as the drawer shows it.
fn now_text() -> String {
    chrono::Local::now().format("%H:%M").to_string()
}

/// A clean up a phone confirmed, counting down to its start.
pub(super) struct Pending {
    /// Ticks once a second, then starts the removal; dropped, it stops.
    countdown: Task<()>,
    pub(super) device: String,
    ids: Vec<usize>,
    scan: ScanRef,
    pub(super) starts_in: u64,
}

/// Who started a run from a phone, for its report and the log.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Audit {
    at: String,
    pub(super) device: String,
    /// What was asked for, by label: ids mean nothing after a rescan.
    pub(super) labels: Vec<String>,
}

impl Audit {
    pub(super) fn new(device: String, items: &[Item]) -> Self {
        Self {
            at: now_text(),
            device,
            labels: items
                .iter()
                .take(AUDIT_LABELS)
                .map(|item| rows::label(item.target()))
                .collect(),
        }
    }

    /// The report's line.
    pub(super) fn line(&self) -> String {
        trf(
            "Started from {} at {}: {}",
            &[&self.device, &self.at, &clip(&self.labels.join(", "))],
        )
    }
}

/// What phones asked of a drawer.
#[derive(Debug, Default)]
pub(super) struct Phone {
    /// Who started the run under way, until its summary takes it.
    pub(super) audit: Option<Audit>,
    /// The latest refusals, oldest first.
    refused: VecDeque<PhoneRefused>,
    /// The latest refusal is newer than the last request taken.
    show_refused: bool,
}

impl Phone {
    fn refuse(&mut self, device: &str, refusal: &PhoneRefusal) {
        if self.refused.len() == REFUSALS {
            self.refused.pop_front();
        }
        self.refused.push_back(PhoneRefused {
            at: now_text(),
            code: refusal.code(),
            device: device.to_owned(),
            message: refusal.to_string(),
        });
        self.show_refused = true;
    }

    /// The latest refusal, while no later request was taken.
    pub(super) fn latest(&self) -> Option<&PhoneRefused> {
        self.refused.back().filter(|_| self.show_refused)
    }

    #[cfg(test)]
    pub(super) fn refused_count(&self) -> usize {
        self.refused.len()
    }
}

/// Writes a refusal to the log, at most once every [`LOG_EVERY`]: a phone
/// sending the same stale request must not flood it.
fn log_refusal(device: &str, refusal: &PhoneRefusal) {
    static LOGGED: Mutex<Option<Instant>> = Mutex::new(None);
    let now = Instant::now();
    let mut logged = LOGGED.lock().unwrap_or_else(PoisonError::into_inner);
    if logged.is_some_and(|at| now.duration_since(at) < LOG_EVERY) {
        return;
    }
    *logged = Some(now);
    tracing::warn!(device, code = refusal.code(), %refusal, "Clean up from a phone refused");
}

impl CleanupDrawer {
    /// A phone's clean up counts down.
    pub(super) fn starting(&self) -> bool {
        matches!(self.removal, Some(Removal::Pending(_)))
    }
}

impl HerdrWindow {
    /// What a phone reads: the drawer's state, the lines it may tick, the
    /// scan they came from, the last run's report, and the latest refusal.
    /// Never scans, opens, or changes anything.
    pub(crate) fn phone_cleanup_view(&self, window: &Window) -> PhoneView {
        let state = self.control_cleanup_state();
        let Some(drawer) = &self.cleanup_drawer else {
            return PhoneView {
                lines: Vec::new(),
                more: Default::default(),
                refused: None,
                report: None,
                scan: None,
                state,
            };
        };
        let listing = drawer.listing();
        let (lines, more) = listing.map(lines::offered).unwrap_or_default();
        PhoneView {
            lines,
            more,
            refused: drawer.phone.latest().cloned(),
            report: drawer
                .summary
                .as_ref()
                .map(|summary| summary.run_summary(drawer.run_space.changes())),
            scan: drawer
                .scan_id
                .filter(|_| listing.is_some())
                .map(|id| ScanRef {
                    id,
                    window: window_id(window),
                }),
            state,
        }
    }

    /// A phone confirmed `request`: checks every guard, then counts down
    /// [`PHONE_DELAY_SECS`] before the removal starts. Returns the delay.
    pub(crate) fn phone_cleanup_remove(
        &mut self,
        request: PhoneRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<u64, PhoneRefusal> {
        self.phone_cleanup_remove_with(request, &super::SCAN, run_removal, Wire::LIVE, window, cx)
    }

    /// [`Self::phone_cleanup_remove`] with the removal that runs, so a test
    /// can watch what it is given instead of deleting.
    pub(super) fn phone_cleanup_remove_with(
        &mut self,
        request: PhoneRequest,
        slot: &'static Slot,
        run: impl FnOnce(Selection, &Job<'_, Option<RemoveProgress>>) -> Outcome + Send + 'static,
        wire: Wire,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<u64, PhoneRefusal> {
        let device = device_name(&request.device);
        let claimed = self
            .phone_items(request.scan, &request.ids, window)
            .and_then(|_| {
                self.claim_cleanup_run(Phase::Countdown, window)
                    .ok_or(PhoneRefusal::Busy)
            });
        let claim = match claimed {
            Ok(claim) => claim,
            Err(refusal) => {
                self.refuse_phone(&device, &refusal, cx);
                return Err(refusal);
            }
        };
        let countdown = self.count_down(slot, run, wire, window, cx);
        let Some(drawer) = &mut self.cleanup_drawer else {
            return Err(PhoneRefusal::Changed);
        };
        drawer.claim = Some(claim);
        drawer.removal = Some(Removal::Pending(Pending {
            countdown,
            device: device.clone(),
            ids: request.ids,
            scan: request.scan,
            starts_in: PHONE_DELAY_SECS,
        }));
        drawer.notice = None;
        drawer.phone.show_refused = false;
        tracing::info!(device = %device, "Clean up from a phone waits to start");
        self.announce_phone_cleanup(&device, cx);
        cx.notify();
        Ok(PHONE_DELAY_SECS)
    }

    /// Tells the computer a phone's clean up waits: a notice that goes to
    /// the OS notification center under system delivery (macOS, Linux;
    /// Windows shows none) and is a toast otherwise. Unlike the app's own
    /// feedback it is not client-local, which never leaves the window; the
    /// drawer's banner shows it either way.
    fn announce_phone_cleanup(&mut self, device: &str, cx: &mut Context<Self>) {
        let now = Instant::now();
        let notice = phone_notice(device, now).with_snapshot(self.live.snapshot.as_deref());
        if let Some(endpoint) = self.endpoints.get_mut(self.selected_endpoint) {
            endpoint.toasts.receive([notice]);
        }
        self.tick_toasts(self.menu.page.is_some() || self.toasts_hidden, now);
        cx.notify();
    }

    /// The phone's Cancel: clears the waiting clean up only when it is the
    /// one `scan` named, so the phone never shows "cancelled" for one that
    /// went ahead or another's.
    pub(crate) fn phone_cleanup_cancel(
        &mut self,
        scan: ScanRef,
        cx: &mut Context<Self>,
    ) -> Result<(), PhoneRefusal> {
        let waiting = self
            .cleanup_drawer
            .as_ref()
            .and_then(|drawer| drawer.removal.as_ref())
            .is_some_and(
                |removal| matches!(removal, Removal::Pending(pending) if pending.scan == scan),
            );
        if !waiting {
            return Err(PhoneRefusal::NothingPending);
        }
        self.cancel_phone_cleanup(cx);
        Ok(())
    }

    /// Cancel at the computer or from the phone: dropping the waiting
    /// clean up drops its countdown with it.
    pub(super) fn cancel_phone_cleanup(&mut self, cx: &mut Context<Self>) {
        if let Some(drawer) = &mut self.cleanup_drawer
            && drawer.starting()
        {
            drawer.removal = None;
            drawer.claim = None;
            tracing::info!("Clean up from a phone cancelled");
            cx.notify();
        }
    }

    /// The items a phone's `ids` name, behind the guards of a request: the
    /// same window and the latest scan of any window, nothing waiting,
    /// running, or being confirmed here, ids among the lines a phone may
    /// remove, this machine's own daemon, and each worktree still one its
    /// merged pull request offers.
    fn phone_items(
        &self,
        scan: ScanRef,
        ids: &[usize],
        window: &Window,
    ) -> Result<Vec<Item>, PhoneRefusal> {
        let drawer = self.cleanup_drawer.as_ref().ok_or(PhoneRefusal::Changed)?;
        let listing = drawer.listing().ok_or(PhoneRefusal::Changed)?;
        if scan.window != window_id(window)
            || drawer.stale
            || drawer.scan_id != Some(scan.id)
            || scan.id != latest_scan_id()
        {
            return Err(PhoneRefusal::Changed);
        }
        if drawer.removal.is_some() || drawer.confirming {
            return Err(PhoneRefusal::Busy);
        }
        let items = lines::picked(listing, ids)?;
        // The device the scan ran on, whatever the window shows now.
        let snapshot = self.run_snapshot()?;
        let shown = self.worktree_block().is_none();
        let cache = &self.menu.pr_cache;
        // shortcut: cwds as given, not resolved, since resolving touches the
        // disk on the UI thread; a pane under a symlink to the worktree is
        // caught by the scan's mark and the daemon's own refusal instead.
        let open = pane_cwds(snapshot);
        for item in &items {
            // Worktrees are held back while another device is shown.
            let Target::Workspace(tree) = item.target() else {
                continue;
            };
            if !shown {
                continue;
            }
            // The scan's mark may be old: a pane opened in it since counts.
            if tree
                .path
                .as_deref()
                .is_some_and(|path| crate::cleanup::inside(&open, path))
            {
                return Err(PhoneRefusal::Workspace(rows::label(item.target())));
            }
            let offered = crate::merged_cleanup::candidates(snapshot, |input| cache.get(input))
                .any(|candidate| {
                    candidate.workspace == tree.workspace && Some(candidate.number) == tree.number
                });
            if !offered {
                return Err(PhoneRefusal::Workspace(rows::label(item.target())));
            }
        }
        Ok(items)
    }

    /// Ticks the banner once a second, then starts what the phone asked.
    fn count_down(
        &self,
        slot: &'static Slot,
        run: impl FnOnce(Selection, &Job<'_, Option<RemoveProgress>>) -> Outcome + Send + 'static,
        wire: Wire,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let executor = cx.background_executor().clone();
        cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                for _ in 0..PHONE_DELAY_SECS {
                    executor.timer(Duration::from_secs(1)).await;
                    let ticked = this.update(cx, |this, cx| {
                        if let Some(drawer) = &mut this.cleanup_drawer
                            && let Some(Removal::Pending(pending)) = &mut drawer.removal
                        {
                            pending.starts_in = pending.starts_in.saturating_sub(1);
                            cx.notify();
                        }
                    });
                    if ticked.is_err() {
                        return;
                    }
                }
                let _ = this.update_in(cx, |this, window, cx| {
                    this.start_phone_cleanup(slot, run, wire, window, cx);
                });
            },
        )
    }

    /// The countdown ran out: every guard again, then the removal.
    fn start_phone_cleanup(
        &mut self,
        slot: &'static Slot,
        run: impl FnOnce(Selection, &Job<'_, Option<RemoveProgress>>) -> Outcome + Send + 'static,
        wire: Wire,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        let pending = match drawer.removal.take() {
            Some(Removal::Pending(pending)) => pending,
            other => {
                drawer.removal = other;
                return;
            }
        };
        let Pending {
            countdown,
            device,
            ids,
            scan,
            ..
        } = pending;
        // The countdown is the caller: let it finish, never drop it mid-poll.
        countdown.detach();
        let started = match self.phone_items(scan, &ids, window) {
            Ok(items) => self.start_cleanup_from(
                items,
                Requester::Phone(device.clone()),
                slot,
                run,
                wire,
                window,
                cx,
            ),
            Err(refusal) => Err(refusal),
        };
        if let Err(refusal) = started {
            if let Some(drawer) = &mut self.cleanup_drawer {
                drawer.claim = None;
            }
            self.refuse_phone(&device, &refusal, cx);
        }
        cx.notify();
    }

    /// Keeps `refusal` for the drawer and the phone, and logs it.
    fn refuse_phone(&mut self, device: &str, refusal: &PhoneRefusal, cx: &mut Context<Self>) {
        log_refusal(device, refusal);
        if let Some(drawer) = &mut self.cleanup_drawer {
            drawer.phone.refuse(device, refusal);
            cx.notify();
        }
    }

    /// Snapshots phone-eligible AI cleanup candidates and enabled assistant model
    /// from the active drawer scan without blocking the UI thread.
    pub(crate) fn phone_cleanup_ai_candidates(
        &self,
        cx: &gpui::App,
    ) -> Result<(Vec<crate::cleanup::AiCandidate>, Option<String>), PhoneRefusal> {
        let drawer = self.cleanup_drawer.as_ref().ok_or(PhoneRefusal::Changed)?;
        let listing = drawer.listing().ok_or(PhoneRefusal::Changed)?;
        if drawer.removal.is_some() || drawer.confirming {
            return Err(PhoneRefusal::Busy);
        }
        let (lines, _) = lines::offered(listing);
        let phone_ids: std::collections::HashSet<usize> = lines
            .into_iter()
            .filter(|line| line.phone)
            .map(|line| line.id)
            .collect();
        let candidates = listing.ai_candidates(Some(&phone_ids));
        let company = crate::company::active(cx);
        let model = company
            .assistant
            .enabled
            .then(|| company.assistant.model().to_owned());
        Ok((candidates, model))
    }
}

#[cfg(test)]
impl HerdrWindow {
    /// A phone's countdown over the drawer's report, which never ends on
    /// its own, holding the run's claim as a real one does.
    pub(super) fn seed_cleanup_countdown(&mut self, window: &mut Window, _: &mut Context<Self>) {
        let claim = self.claim_cleanup_run(Phase::Countdown, window);
        if let Some(drawer) = &mut self.cleanup_drawer {
            drawer.claim = claim;
            drawer.removal = Some(Removal::Pending(Pending {
                countdown: Task::ready(()),
                device: "Pixel".into(),
                ids: Vec::new(),
                scan: ScanRef { id: 0, window: 0 },
                starts_in: PHONE_DELAY_SECS,
            }));
        }
    }

    /// The countdown's seconds left, while one runs.
    pub(super) fn phone_starts_in(&self) -> Option<u64> {
        match self.cleanup_drawer.as_ref()?.removal.as_ref()? {
            Removal::Pending(pending) => Some(pending.starts_in),
            _ => None,
        }
    }
}
