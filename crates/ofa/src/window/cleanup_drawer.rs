//! The Clean up drawer on the window's right: scans this machine for what
//! could be freed, and shows it by group with sizes and why anything is kept.
//! The user ticks what to delete and confirms; `cleanup` checks each item
//! again as it removes it. Scan and removal run on a thread of their own
//! (see `background_run`) and share one slot. Closing the drawer while they
//! run hides it, and they go on (see `background`); Stop cancels them.
mod ai;
mod auto;
mod background;
mod cached;
mod control;
mod group_view;
mod home_rows;
mod palette;
mod phone;
mod pick;
mod pin;
mod reasons;
mod remote;
mod removal;
mod report;
mod revalidate;
mod rows;
mod scheduled;
mod scheduled_device;
mod view;

use self::{
    ai::AiPickState,
    pick::Listing,
    removal::{Removal, Summary},
};
pub(crate) use self::{
    auto::ScanOrigin,
    background::Leave,
    cached::DrawerView,
    rows::bytes_text,
    scheduled::{
        automatic_countdown_secs, cancel_automatic_cleanup, start_automatic_cleanup,
        start_scheduled_cleanup,
    },
    scheduled_device::start_next_scheduled_device,
};
use super::{HerdrWindow, drawer_kit::bars};
use crate::{
    background_run::{self, Job, Slot},
    cleanup::{self, Input, Report, RunSpace, Snapshot, Step},
    housekeeping::run::{Phase, RunClaim},
    i18n::{tr, trf},
};
use gpui::{prelude::*, *};
use std::{
    cell::Cell,
    collections::HashSet,
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// One scan at a time across every window: two would walk the same disks.
static SCAN: Slot = Slot::new();

/// Whether a scan or a removal holds the slot every window shares.
pub(crate) fn cleanup_scan_running() -> bool {
    SCAN.is_taken()
}

/// How long the drawer takes to slide in.
const SLIDE: Duration = Duration::from_millis(180);

/// What a finished scan hands the drawer.
struct Scanned {
    /// The directories panes are in, as given and as they resolve.
    open: Vec<PathBuf>,
    polkit_installed: bool,
    report: Report,
}

/// What a finished scan found: this machine's report or an SSH device's.
enum Found {
    Device(Box<remote::Device>),
    Local(Box<Scanned>),
}

/// Why there is nothing to show.
#[derive(Debug)]
enum Failure {
    /// Another scan is still running or still stopping.
    Busy,
    /// Clean up runs in the window called this.
    Claimed(String),
    /// Another scan or removal holds the slot when a removal starts.
    RemovalBusy,
    /// A removal's thread ended without a result.
    RemovalStopped,
    /// The shown session is not this machine's own daemon, whose paths and
    /// Docker the scan could not mean.
    NotLocal,
    Scan(cleanup::Error),
    Spawn(std::io::Error),
    /// The scan's thread ended without a result.
    Stopped,
}

impl Failure {
    fn text(&self) -> String {
        match self {
            Self::Busy => {
                tr("A scan is still running or stopping. Close this and try again.").to_owned()
            }
            Self::Claimed(window) => trf("Clean up is running in window {}", &[window]),
            Self::NotLocal => {
                tr("Clean up scans this machine. Switch to its local session.").to_owned()
            }
            Self::Scan(error) => remote::scan_text(error),
            Self::Spawn(error) => error.to_string(),
            Self::Stopped => tr("The scan stopped unexpectedly.").to_owned(),
            Self::RemovalBusy => {
                tr("A scan or removal is still running or stopping. Close this and try again.")
                    .to_owned()
            }
            Self::RemovalStopped => {
                tr("The removal stopped unexpectedly. Some items may already have been deleted.")
                    .to_owned()
            }
        }
    }
}

impl Failure {
    /// `error` of a removal, which says things a scan's does not.
    fn removal(error: background_run::Error) -> Self {
        match error {
            background_run::Error::AlreadyRunning => Self::RemovalBusy,
            background_run::Error::Stopped => Self::RemovalStopped,
            other => other.into(),
        }
    }
}

impl From<background_run::Error> for Failure {
    fn from(error: background_run::Error) -> Self {
        match error {
            background_run::Error::AlreadyRunning => Self::Busy,
            background_run::Error::Spawn(error) => Self::Spawn(error),
            background_run::Error::Stopped => Self::Stopped,
        }
    }
}

/// Why the last attempt to remove did not start. It is told through the
/// scan that follows it, and dropped by the one after.
#[derive(Debug)]
struct Notice {
    failure: Failure,
    /// A scan finished since it was set.
    scanned: bool,
}

impl From<Failure> for Notice {
    fn from(failure: Failure) -> Self {
        Self {
            failure,
            scanned: false,
        }
    }
}

/// Asks the scan to stop when dropped, which only Stop, a replacing scan of
/// an idle drawer or the window closing do: hiding the drawer keeps it.
struct Canceller(Arc<AtomicBool>);

impl Canceller {
    fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }
}

impl Drop for Canceller {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

enum Scan {
    Done(Box<Listing>),
    Failed(Failure),
    Running {
        progress: Arc<Mutex<Option<Step>>>,
        _cancel: Canceller,
    },
}

pub(crate) struct CleanupDrawer {
    ai_pick: Option<AiPickState>,
    /// Why the automatic run after the scan did not go ahead.
    auto_note: Option<auto::AutoNote>,
    /// The app's one clean up run, held from a scan's start until it settles
    /// and from a removal's confirmation through its worktrees.
    claim: Option<RunClaim>,
    collapsed: HashSet<rows::Kind>,
    /// The confirmation is open.
    confirming: bool,
    /// Keyboard focus of the drawer, so Escape is its own only while the user
    /// is in it; None until shown in a window.
    focus: Option<FocusHandle>,
    /// Items the removal was never given: worktrees, while the window shows
    /// another device than the run's. Its result lists them.
    held_back: Vec<cleanup::Skipped>,
    /// Why the last attempt to remove did not start.
    notice: Option<Notice>,
    /// Who started the scan; only the person at the computer's may delete
    /// on its own (see `auto`).
    origin: ScanOrigin,
    /// What phones asked of this drawer; kept across scans.
    phone: phone::Phone,
    /// The device the scan ran on; every later step checks it is still that one.
    pin: Option<cleanup::RunPin>,
    /// Whether OFA's Polkit helper + rule is currently installed on Linux.
    polkit_installed: bool,
    /// Where the removal's bar was last drawn going.
    progress_shown: Cell<bars::Eased>,
    /// Password prompts the open confirmation announces.
    prompts: usize,
    /// Whether to install OFA's Polkit policy on the first admin cleanup.
    remember_polkit: bool,
    /// Set while something is being removed.
    removal: Option<Removal>,
    revoking_polkit: bool,
    /// Free space around the last run: `before` is that of the scan it started from.
    run_space: RunSpace,
    scan: Scan,
    /// The finished scan's id, unique across windows, which a phone's
    /// request must name.
    scan_id: Option<u64>,
    /// Free space read, off the UI thread, alongside this scan.
    scan_space: Snapshot,
    /// The listing predates a removal that settled while hidden: showing
    /// the drawer again scans first.
    stale: bool,
    /// What the last removal did, kept across the scan that follows it.
    summary: Option<Summary>,
    /// False while hidden: what it runs goes on unseen.
    visible: bool,
    _ai_task: Option<Task<()>>,
    /// Follows the automatic run's pick; dropped with the drawer.
    _auto_task: Option<Task<()>>,
    /// Follows the scan or the removal; dropped with the drawer.
    _task: Option<Task<()>>,
}

impl CleanupDrawer {
    fn new(scan: Scan, task: Option<Task<()>>) -> Self {
        Self {
            ai_pick: None,
            auto_note: None,
            claim: None,
            collapsed: HashSet::new(),
            confirming: false,
            focus: None,
            held_back: Vec::new(),
            notice: None,
            // Whoever starts a scan says so; until then it deletes nothing.
            origin: ScanOrigin::Rescan,
            phone: phone::Phone::default(),
            pin: None,
            polkit_installed: false,
            progress_shown: Cell::default(),
            prompts: 0,
            remember_polkit: cfg!(target_os = "linux"),
            removal: None,
            revoking_polkit: false,
            run_space: RunSpace::default(),
            scan,
            scan_id: None,
            scan_space: Snapshot::default(),
            stale: false,
            summary: None,
            visible: true,
            _ai_task: None,
            _auto_task: None,
            _task: task,
        }
    }

    fn failed(failure: Failure) -> Self {
        Self::new(Scan::Failed(failure), None)
    }
}

/// `cwds` as given and, where it differs, as it resolves, so a pane in a
/// symlinked folder still counts as inside its checkout. Touches the disk:
/// call it on the scan's thread.
fn with_resolved(cwds: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut all = Vec::with_capacity(cwds.len());
    for cwd in cwds {
        if let Ok(resolved) = std::fs::canonicalize(&cwd)
            && resolved != cwd
        {
            all.push(resolved);
        }
        all.push(cwd);
    }
    all
}

impl HerdrWindow {
    pub(super) fn toggle_cleanup_drawer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shown_cleanup_drawer().is_some() {
            self.close_cleanup_drawer(cx);
            return;
        }
        self.open_cleanup_drawer(ScanOrigin::User, window, cx);
    }

    /// Opens the drawer for `origin`: a hidden one shows again, else a
    /// fresh scan. Only with none shown.
    fn open_cleanup_drawer(
        &mut self,
        origin: ScanOrigin,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // One drawer at a time.
        self.close_claude_drawer(cx);
        self.close_orchestrator_popup(window, cx);
        if !self.reshow_cleanup_drawer(window, cx) {
            self.scan_cleanup(origin, window, cx);
        }
    }

    /// Scans this machine from scratch for `origin`, in the drawer that is
    /// open or opens. A drawer that runs something is never replaced: a
    /// hidden one shows again instead.
    fn scan_cleanup(&mut self, origin: ScanOrigin, window: &mut Window, cx: &mut Context<Self>) {
        self.scan_cleanup_with(origin, &SCAN, cleanup::scan_remote, window, cx);
    }

    /// The endpoint a scan for `origin` covers: a rescan stays on the
    /// device the drawer's list came from, even when another is shown now;
    /// any other scan covers the one shown.
    fn cleanup_scan_index(&self, origin: ScanOrigin) -> usize {
        let pinned = self
            .cleanup_drawer
            .as_ref()
            .and_then(|drawer| drawer.pin.as_ref())
            .and_then(|pin| {
                self.endpoints
                    .iter()
                    .position(|endpoint| endpoint.id == pin.endpoint_id)
            });
        match (origin, pinned) {
            (ScanOrigin::Rescan, Some(index)) => index,
            _ => self.selected_endpoint,
        }
    }

    /// [`Self::scan_cleanup`] under `slot`, an SSH device scanned through
    /// `scan_device`, so a test stands in for the device.
    fn scan_cleanup_with(
        &mut self,
        origin: ScanOrigin,
        slot: &'static Slot,
        scan_device: impl FnOnce(
            &crate::teleport::Host,
            &[String],
            &AtomicBool,
        ) -> Result<cleanup::RemoteScanned, cleanup::RemoteError>
        + Send
        + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(drawer) = &mut self.cleanup_drawer
            && (drawer.starting() || drawer.busy())
        {
            if !drawer.visible {
                self.reshow_cleanup_drawer(window, cx);
                return;
            }
            if drawer.starting() {
                drawer.notice = Some(Failure::RemovalBusy.into());
            }
            return cx.notify();
        }
        let index = self.cleanup_scan_index(origin);
        let snapshot = match self.cleanup_scan_target(index) {
            Ok(remote::ScanTarget::Local(snapshot)) => snapshot,
            Ok(remote::ScanTarget::Device(target)) => {
                // Its space comes with its scan; this machine's disks are not read.
                let job = remote::device_job(target, scan_device);
                self.start_found_scan_at(slot, job, index, window, cx);
                if let Some(drawer) = &mut self.cleanup_drawer {
                    drawer.origin = origin;
                }
                return;
            }
            Err(failure) => {
                return self.show_cleanup_drawer(CleanupDrawer::failed(failure), window, cx);
            }
        };
        let job = self.scan_job(snapshot, Vec::new());
        let job =
            move |run: &Job<'_, Option<Step>>| job(run).map(|found| Found::Local(Box::new(found)));
        // Beside the scan, never in it: a hung mount must not stall Clean up.
        let space = Snapshot::start();
        self.start_found_scan_at(slot, job, index, window, cx);
        if let Some(drawer) = &mut self.cleanup_drawer {
            drawer.origin = origin;
            drawer.scan_space = space.clone();
        }
        self.notify_when_read(space, window, cx);
    }

    /// The scan of the device `snapshot` shows, with the panes open there
    /// and in `also_open`.
    fn scan_job(
        &self,
        snapshot: &herdr_client::protocol::ClientShellSnapshot,
        also_open: Vec<PathBuf>,
    ) -> impl FnOnce(&Job<'_, Option<Step>>) -> cleanup::Result<Scanned> + Send + 'static + use<>
    {
        let cache = &self.menu.pr_cache;
        let mut input = Input::new(
            snapshot,
            |input| cache.get(input),
            |input| cache.looked_up(input),
        );
        input.running = cleanup::RunningPolicy::from(&self.config.cleanup);
        let cwds: Vec<PathBuf> = snapshot
            .panes
            .iter()
            .flat_map(|pane| [&pane.cwd, &pane.foreground_cwd])
            .flatten()
            .map(PathBuf::from)
            .filter(|cwd| cwd.is_absolute())
            .chain(also_open)
            .collect();
        move |job| {
            let report = cleanup::scan(&input, chrono::Utc::now(), job.cancel_flag(), |step| {
                *job.progress()
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = Some(step);
            })?;
            Ok(Scanned {
                open: with_resolved(cwds),
                polkit_installed: cleanup::polkit::polkit_active(),
                report,
            })
        }
    }

    /// Repaints once `space` has been read, so what shows it never stays on
    /// "reading". Polls with a growing wait, bounded; off the render path.
    /// A read slower than the bound (about half a minute) is picked up by
    /// the next finished scan or the next time the drawer is shown.
    fn notify_when_read(&self, space: Snapshot, window: &mut Window, cx: &mut Context<Self>) {
        let executor = cx.background_executor().clone();
        cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let mut wait = Duration::from_millis(25);
                for _ in 0..12 {
                    if space.get().is_some() {
                        break;
                    }
                    executor.timer(wait).await;
                    wait = (wait * 2).min(Duration::from_secs(5));
                }
                // One last look: a read landing during the final wait still repaints.
                if space.get().is_some() {
                    let _ = this.update(cx, |this, cx| {
                        this.settle_cleanup_space();
                        cx.notify();
                    });
                }
            },
        )
        .detach();
    }

    /// Opens the drawer on `job`, run under `slot`, and follows it. The
    /// claim of the removal before it carries over; else the scan claims.
    #[cfg(test)]
    fn start_cleanup_scan(
        &mut self,
        slot: &'static Slot,
        job: impl FnOnce(&Job<'_, Option<Step>>) -> cleanup::Result<Scanned> + Send + 'static,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let job =
            move |run: &Job<'_, Option<Step>>| job(run).map(|found| Found::Local(Box::new(found)));
        let index = self.selected_endpoint;
        self.start_found_scan_at(slot, job, index, window, cx);
    }

    /// Starts `job`, a scan of endpoint `index`, pinned to that endpoint.
    fn start_found_scan_at(
        &mut self,
        slot: &'static Slot,
        job: impl FnOnce(&Job<'_, Option<Step>>) -> cleanup::Result<Found> + Send + 'static,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let claim = self
            .take_cleanup_claim()
            .or_else(|| self.claim_cleanup_run(Phase::Scanning, window));
        let Some(claim) = claim else {
            let failed = CleanupDrawer::failed(background::claimed());
            return self.show_cleanup_drawer(failed, window, cx);
        };
        let pin = self.cleanup_pin_at(index);
        let drawer = self.scan_drawer(slot, job, claim, pin, window, cx);
        self.show_cleanup_drawer(drawer, window, cx);
    }

    /// A drawer following `job`, run under `slot`, which holds `claim` and
    /// is pinned to `pin`; a failed one when the job could not start.
    fn scan_drawer(
        &mut self,
        slot: &'static Slot,
        job: impl FnOnce(&Job<'_, Option<Step>>) -> cleanup::Result<Found> + Send + 'static,
        claim: RunClaim,
        pin: Option<cleanup::RunPin>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> CleanupDrawer {
        claim.set_phase(Phase::Scanning);
        match background_run::start(slot, "ofa-cleanup-scan", None, job) {
            Ok(run) => {
                let progress = run.progress();
                let cancel = Canceller(run.canceller());
                let task = background_run::watch(run, window, cx, |this, outcome, window, cx| {
                    this.finish_cleanup_scan(outcome, window, cx);
                });
                let mut drawer = CleanupDrawer::new(
                    Scan::Running {
                        progress,
                        _cancel: cancel,
                    },
                    Some(task),
                );
                drawer.claim = Some(claim);
                drawer.pin = pin;
                drawer
            }
            Err(error) => CleanupDrawer::failed(error.into()),
        }
    }

    /// Shows `drawer` in place of the open one, keeping what its last
    /// removal did. The old one's task may be the caller, so it is let go
    /// to finish.
    fn show_cleanup_drawer(
        &mut self,
        mut drawer: CleanupDrawer,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        drawer.focus = Some(focus);
        self.place_cleanup_drawer(drawer, cx);
    }

    /// Puts `drawer` in place of the open one, as [`Self::show_cleanup_drawer`]
    /// does, without touching focus.
    fn place_cleanup_drawer(&mut self, mut drawer: CleanupDrawer, cx: &mut Context<Self>) {
        if let Some(mut old) = self.cleanup_drawer.take() {
            drawer.summary = old.summary.take();
            drawer.run_space = std::mem::take(&mut old.run_space);
            drawer.notice = old.notice.take().filter(|notice| !notice.scanned);
            // A waiting clean up is not carried: it goes with the old drawer.
            drawer.phone = std::mem::take(&mut old.phone);
            if drawer.claim.is_none() && drawer.busy() {
                drawer.claim = old.claim.take();
            }
            if let Some(task) = old._task.take() {
                task.detach();
            }
        }
        self.cleanup_drawer = Some(drawer);
        // The last run's space may have landed after `notify_when_read`
        // stopped looking; a drawer shown again picks it up.
        self.settle_cleanup_space();
        cx.notify();
    }

    fn finish_cleanup_scan(
        &mut self,
        outcome: Result<cleanup::Result<Found>, background_run::Error>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        if let Some(notice) = &mut drawer.notice {
            notice.scanned = true;
        }
        // Looking at a report blocks nothing, unless the run goes on to
        // delete on its own.
        let claim = drawer.claim.take();
        let (polkit_installed, scan) = match outcome {
            Ok(Ok(Found::Local(scanned))) => (
                scanned.polkit_installed,
                Scan::Done(Box::new(Listing::new(&scanned.report, &scanned.open))),
            ),
            Ok(Ok(Found::Device(device))) => {
                drawer.scan_space = Snapshot::ready(device.mounts());
                (false, Scan::Done(Box::new(device.listing())))
            }
            Ok(Err(error)) => (false, Scan::Failed(Failure::Scan(error))),
            Err(error) => (false, Scan::Failed(error.into())),
        };
        drawer.scan = scan;
        drawer.polkit_installed = polkit_installed;
        if polkit_installed {
            drawer.remember_polkit = false;
        }
        drawer.scan_id = matches!(drawer.scan, Scan::Done(_)).then(phone::next_scan_id);
        self.settle_cleanup_space();
        self.tell_hidden_scan(window, cx);
        self.auto_after_scan(claim, window, cx);
        cx.notify();
    }

    /// Escape in the drawer: cancels the confirmation first, then puts the
    /// drawer away and hands focus back to the window. A run goes on hidden.
    fn cleanup_drawer_escape(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(drawer) = self.shown_cleanup_drawer() else {
            return;
        };
        if drawer.confirming {
            return self.cancel_cleanup_removal_ask(cx);
        }
        self.close_cleanup_drawer(cx);
        window.focus(&self.focus, cx);
    }

    fn toggle_cleanup_group(&mut self, kind: rows::Kind, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        if !drawer.collapsed.remove(&kind) {
            drawer.collapsed.insert(kind);
        }
        cx.notify();
    }

    /// Ticks or clears one removable item, unless a removal runs.
    fn toggle_cleanup_item(&mut self, item: usize, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        if let (Scan::Done(listing), None) = (&mut drawer.scan, &drawer.removal) {
            listing.toggle(item);
            cx.notify();
        }
    }

    fn toggle_cleanup_group_ticks(&mut self, kind: rows::Kind, cx: &mut Context<Self>) {
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        if let (Scan::Done(listing), None) = (&mut drawer.scan, &drawer.removal) {
            listing.toggle_group(kind);
            cx.notify();
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
