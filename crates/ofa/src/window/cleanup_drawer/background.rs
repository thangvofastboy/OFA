//! The drawer holds its run: closing it, Escape, another drawer or another
//! device hide it while a scan or removal runs, which goes on unseen, and
//! only Stop cancels. Every path that would replace a hidden busy drawer
//! shows it again instead, since dropping it would cancel what it runs.
//!
//! While hidden, a status bar chip follows the run and shows the drawer
//! again on a click; a run that settles hidden says so in a toast and, when
//! notifications are on, on the desktop.
//!
//! One clean up runs at a time in the app (`housekeeping::run`): a run
//! claims before it scans or removes, holds the claim while it runs, and
//! hands it to the scan that follows its removal.
use super::{
    CleanupDrawer, Failure, HerdrWindow, Scan, ScanOrigin,
    removal::{Removal, Requester},
    rows,
};
use crate::{
    housekeeping::{
        JobKind, Trigger,
        run::{self, Phase, RunClaim, Start},
    },
    i18n::{tr, trf},
    progress::Progress,
    window::Flash,
};
use gpui::{prelude::*, *};
use std::sync::PoisonError;

/// Why the drawer is put away.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Leave {
    /// The user closed it: its Close button, Escape or the right bar. A
    /// countdown is not a removal yet, so closing cancels it.
    Close,
    /// Another drawer or another device takes its place. A countdown goes
    /// on hidden.
    MakeRoom,
}

impl CleanupDrawer {
    /// A scan, a removal or its worktrees runs, which dropping would stop.
    pub(super) fn busy(&self) -> bool {
        matches!(self.scan, Scan::Running { .. })
            || matches!(
                self.removal,
                Some(Removal::Running { .. } | Removal::Worktrees(_))
            )
    }

    /// Asks what runs to stop, unless a command runs as the administrator:
    /// false then, and nothing is asked.
    pub(super) fn stop(&self) -> bool {
        match &self.removal {
            Some(Removal::Running { .. }) => return self.let_go(),
            Some(Removal::Worktrees(stage)) => stage.cancel(),
            _ => {}
        }
        if let Scan::Running { _cancel, .. } = &self.scan {
            _cancel.cancel();
        }
        true
    }
}

impl HerdrWindow {
    /// The drawer while it shows; None while closed or hidden.
    pub(crate) fn shown_cleanup_drawer(&self) -> Option<&CleanupDrawer> {
        self.cleanup_drawer.as_ref().filter(|drawer| drawer.visible)
    }

    /// Whether the window holds a drawer it does not show.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(crate) fn control_cleanup_hidden(&self) -> bool {
        self.cleanup_drawer
            .as_ref()
            .is_some_and(|drawer| !drawer.visible)
    }

    /// The user closes the drawer.
    pub(crate) fn close_cleanup_drawer(&mut self, cx: &mut Context<Self>) {
        self.leave_cleanup_drawer(Leave::Close, cx);
    }

    /// Puts the drawer away. While something runs it is hidden, never
    /// dropped, and nothing is cancelled, a command run as the administrator
    /// included; otherwise a shown drawer closes. A hidden idle drawer is
    /// kept, so opening it again shows its report.
    pub(crate) fn leave_cleanup_drawer(&mut self, leave: Leave, cx: &mut Context<Self>) {
        let Some(drawer) = &self.cleanup_drawer else {
            return;
        };
        // An automatic run after a scan is for the person looking at it:
        // whatever puts the drawer away cancels it.
        if drawer.starting() && (leave == Leave::Close || drawer.after_scan_pending()) {
            self.cancel_phone_cleanup(cx);
        }
        let Some(drawer) = &mut self.cleanup_drawer else {
            return;
        };
        if drawer.busy() || drawer.starting() {
            drawer.visible = false;
            drawer.confirming = false;
            // A scan finishing unseen is no longer one the person looks at.
            drawer.origin = ScanOrigin::Rescan;
            // The keyboard goes back to the window, not to a handle nothing draws.
            drawer.focus = None;
            return cx.notify();
        }
        if drawer.visible {
            self.cleanup_drawer = None;
            cx.notify();
        }
    }

    /// Shows a hidden drawer again as it was, and says whether there was
    /// one. A listing a removal outdated while hidden is scanned again.
    pub(super) fn reshow_cleanup_drawer(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(drawer) = self
            .cleanup_drawer
            .as_mut()
            .filter(|drawer| !drawer.visible)
        else {
            return false;
        };
        if drawer.stale && !drawer.busy() && !drawer.starting() {
            self.scan_cleanup(ScanOrigin::Rescan, window, cx);
            return true;
        }
        drawer.visible = true;
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        drawer.focus = Some(focus);
        self.settle_cleanup_space();
        cx.notify();
        true
    }

    /// Stop, in the drawer or on its chip: cancels a countdown, or asks the
    /// scan or removal to stop. Refused while a command runs as the
    /// administrator, which is never stopped.
    pub(super) fn stop_cleanup(&mut self, cx: &mut Context<Self>) {
        let Some(drawer) = &self.cleanup_drawer else {
            return;
        };
        if drawer.starting() {
            return self.cancel_phone_cleanup(cx);
        }
        if !drawer.stop() {
            self.show_flash(
                Flash::warning(tr(
                    "Clean up is running a command as the administrator. Wait for it to finish.",
                )),
                cx,
            );
        }
        cx.notify();
    }

    /// Claims the app's one clean up run for this window, starting at `phase`.
    pub(super) fn claim_cleanup_run(&self, phase: Phase, window: &Window) -> Option<RunClaim> {
        self.claim_cleanup_run_by(phase, None, None, window)
    }

    /// [`Self::claim_cleanup_run`] for what `trigger` started, None for a
    /// person, whose run is never recorded, on the SSH device `host` names,
    /// None for this machine.
    pub(super) fn claim_cleanup_run_by(
        &self,
        phase: Phase,
        trigger: Option<Trigger>,
        host: Option<String>,
        window: &Window,
    ) -> Option<RunClaim> {
        run::claim(Start {
            host,
            kind: JobKind::Files,
            phase,
            trigger,
            window: window.window_handle().window_id(),
            window_title: super::super::lifecycle::window_title(&self.live),
        })
    }

    /// The claim an idle drawer still holds, which only the scan after its
    /// removal takes over.
    pub(super) fn take_cleanup_claim(&mut self) -> Option<RunClaim> {
        self.cleanup_drawer
            .as_mut()
            .filter(|drawer| !drawer.busy() && !drawer.starting())
            .and_then(|drawer| drawer.claim.take())
    }
}

impl HerdrWindow {
    /// Why a removal is refused as busy: another window's run, by its
    /// title, or this drawer's own.
    pub(super) fn busy_failure(&self, window: &Window) -> Failure {
        match run::active() {
            Some(run) if run.window != window.window_handle().window_id() => {
                Failure::Claimed(run.window_title)
            }
            _ => Failure::RemovalBusy,
        }
    }
}

/// Why a run could not claim: the window that runs one, when known.
pub(super) fn claimed() -> Failure {
    run::active().map_or(Failure::Busy, |run| Failure::Claimed(run.window_title))
}

/// The chip's line and bar for what `drawer` runs.
fn chip_line(drawer: &CleanupDrawer) -> (String, Progress) {
    let counted = |done: usize, total: usize| {
        let total = total.max(1);
        (
            trf("Cleaning up {}/{}", &[&(done + 1).min(total), &total]),
            Progress::Working(done as f32 / total as f32),
        )
    };
    match &drawer.removal {
        Some(Removal::Pending(pending)) => {
            let line = match &pending.requester {
                Requester::Phone(device) => trf("Clean up from {}", &[device]),
                requester => requester.label(),
            };
            (line, Progress::Busy)
        }
        Some(Removal::Running { progress, .. }) => {
            match progress
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .as_ref()
            {
                Some(step) => counted(step.done, step.total),
                None => (tr("Removing...").to_owned(), Progress::Busy),
            }
        }
        Some(Removal::Worktrees(stage)) => {
            let (handled, total) = stage.counts();
            counted(handled, total)
        }
        None => match &drawer.scan {
            Scan::Running { progress, .. } => {
                rows::scanning(*progress.lock().unwrap_or_else(PoisonError::into_inner))
            }
            Scan::Done(_) | Scan::Failed(_) => (tr("Clean up").to_owned(), Progress::Busy),
        },
    }
}

impl HerdrWindow {
    /// The status bar chip of a hidden drawer that runs something: a click
    /// shows the drawer again, its Stop stops the run where the drawer's would.
    pub(in crate::window) fn render_cleanup_chip(
        &self,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let drawer = self
            .cleanup_drawer
            .as_ref()
            .filter(|drawer| !drawer.visible && (drawer.busy() || drawer.starting()))?;
        let (label, progress) = chip_line(drawer);
        let theme = &self.theme;
        let stop = div()
            .id("status-cleanup-stop")
            .debug_selector(|| "status-cleanup-stop".into())
            .flex_none()
            .px_1()
            .rounded(px(crate::config::corners::control()))
            .text_color(rgb(theme.foreground))
            .hover(|style| style.bg(rgb(theme.hover())))
            .when(drawer.root_running(), |stop| stop.opacity(0.5))
            .child(tr("Stop"))
            // Not a click on the chip, which shows the drawer.
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.stop_cleanup(cx);
                }),
            );
        Some(
            self.update_chip("status-cleanup", "status-cleanup-progress", label, progress)
                .child(stop)
                .on_click(cx.listener(|this, _, window, cx| {
                    this.show_hidden_cleanup(window, cx);
                })),
        )
    }

    /// Shows the hidden drawer again, for its chip and its desktop notice.
    pub(in crate::window) fn show_hidden_cleanup(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_claude_drawer(cx);
        self.close_orchestrator_popup(window, cx);
        self.reshow_cleanup_drawer(window, cx);
    }

    /// A scan settled while hidden: says what it found. Nothing is ticked or
    /// deleted for it.
    pub(super) fn tell_hidden_scan(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(drawer) = self
            .cleanup_drawer
            .as_ref()
            .filter(|drawer| !drawer.visible)
        else {
            return;
        };
        // A scheduled run tells its countdown instead, or nothing.
        if drawer.origin == ScanOrigin::Schedule {
            return;
        }
        let body = match &drawer.scan {
            Scan::Done(listing) => trf(
                "Scan finished: {} items, {}",
                &[&listing.item_count(), &listing.total_size().text()],
            ),
            // The user's own Stop needs no telling.
            Scan::Failed(Failure::Scan(crate::cleanup::Error::Cancelled))
            | Scan::Running { .. } => {
                return;
            }
            Scan::Failed(failure) => failure.text(),
        };
        self.tell_hidden(tr("Clean up"), body, window, cx);
    }

    /// A removal settled while hidden: what it freed, or why it stopped.
    pub(super) fn tell_hidden_removal(&mut self, window: &Window, cx: &mut Context<Self>) {
        let Some(drawer) = self.cleanup_drawer.as_ref() else {
            return;
        };
        let (title, body) = match (&drawer.notice, &drawer.summary) {
            (Some(notice), _) => (tr("Clean up"), notice.failure.text()),
            (None, Some(summary)) => (tr("Clean up finished"), summary.freed_text()),
            (None, None) => return,
        };
        self.tell_hidden(title, body, window, cx);
    }

    pub(super) fn tell_hidden(
        &mut self,
        title: &str,
        body: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.post_cleanup_done(title, body.clone(), window, cx);
        self.background_toast(title, body, cx);
    }

    /// [`Self::tell_hidden`] for a warning before an automatic deletion,
    /// which reaches the desktop even with notifications off.
    pub(super) fn warn_hidden(
        &mut self,
        title: &str,
        body: String,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        self.post_cleanup_warning(title, body.clone(), window, cx);
        self.background_toast(title, body, cx);
    }
}
