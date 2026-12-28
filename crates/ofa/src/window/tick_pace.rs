//! How often a window's tick runs. While something is happening (input, a
//! terminal update, a drag, a dialog waiting on a worker) it keeps the power
//! profile's pace; once the window has been quiet for [`QUIET_AFTER`] it
//! waits up to [`IDLE_TICK`] instead, and any wake cuts that wait short.
//! A wake never makes the loop faster than the profile's pace, so a tick
//! that wakes itself cannot spin.

use super::HerdrWindow;
use gpui::{
    BackgroundExecutor, Context, DispatchPhase, FutureExt as _, IntoElement, MouseDownEvent,
    MouseEvent, MouseMoveEvent, MouseUpEvent, ScrollEvent, Styled as _, Subscription, Task, Window,
    canvas,
};
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

/// How long after the last activity a window keeps its fast pace.
pub(crate) const QUIET_AFTER: Duration = Duration::from_secs(1);

/// How long a quiet window waits between ticks, unless woken sooner.
pub(crate) const IDLE_TICK: Duration = Duration::from_millis(200);

/// What a tick reports back to the loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Report {
    /// The window is in front.
    pub(crate) active: bool,
    /// Something is in progress that needs the fast pace.
    pub(crate) busy: bool,
}

/// When the window last had something to do.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Pace {
    last_activity: Option<Instant>,
}

impl Pace {
    pub(crate) fn note(&mut self, now: Instant) {
        self.last_activity = Some(now);
    }

    /// How much longer than `fast` to wait before the next tick: nothing
    /// within [`QUIET_AFTER`] of activity, else up to [`IDLE_TICK`] in all.
    pub(crate) fn extra_wait(&self, fast: Duration, now: Instant) -> Duration {
        let recent = self
            .last_activity
            .is_some_and(|last| now.saturating_duration_since(last) < QUIET_AFTER);
        match recent {
            true => Duration::ZERO,
            false => IDLE_TICK.saturating_sub(fast),
        }
    }
}

/// Runs `tick` until it returns `None`. `fast` is the profile's pace for a
/// window in front or not; a message on `wake` marks activity and ends a
/// quiet wait early.
pub(crate) async fn run(
    timer: BackgroundExecutor,
    wake: async_channel::Receiver<()>,
    fast: impl Fn(bool) -> Duration,
    mut tick: impl FnMut() -> Option<Report>,
) {
    let mut pace = Pace::default();
    pace.note(timer.now());
    let mut report = Report {
        active: true,
        busy: false,
    };
    loop {
        let fast = fast(report.active);
        timer.timer(fast).await;
        let now = timer.now();
        if report.busy || wake.try_recv().is_ok() {
            pace.note(now);
        }
        let extra = pace.extra_wait(fast, now);
        if !extra.is_zero() && matches!(wake.recv().with_timeout(extra, &timer).await, Ok(Ok(()))) {
            pace.note(timer.now());
        }
        let Some(next) = tick() else {
            break;
        };
        report = next;
    }
}

/// A zero-sized element that wakes the tick on any pointer input in the
/// window, before the element under the pointer handles it.
pub(super) fn pointer_waker(wake: async_channel::Sender<()>) -> impl IntoElement {
    fn listen<Event: MouseEvent>(window: &mut Window, wake: &async_channel::Sender<()>) {
        let wake = wake.clone();
        window.on_mouse_event(move |_: &Event, phase, _, _| {
            if phase == DispatchPhase::Capture {
                let _ = wake.try_send(());
            }
        });
    }
    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            listen::<MouseMoveEvent>(window, &wake);
            listen::<MouseDownEvent>(window, &wake);
            listen::<MouseUpEvent>(window, &wake);
            listen::<ScrollEvent>(window, &wake);
        },
    )
    .absolute()
    .size_0()
}

/// Wakes every window's tick, for a caller outside the window, such as the
/// phone's, that reads or starts what the tick refreshes.
pub(crate) fn wake_ticks(cx: &gpui::App) {
    for handle in crate::autopilot::windows(cx) {
        if let Ok(view) = handle.read(cx) {
            view.wake_tick();
        }
    }
}

impl HerdrWindow {
    /// Runs [`HerdrWindow::tick`] at the paced rate until the window closes.
    pub(super) fn spawn_tick_loop(
        woken: async_channel::Receiver<()>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Task<()> {
        let timer = cx.background_executor().clone();
        cx.spawn_in(window, async move |this, cx| {
            run(timer, woken, crate::power::window_tick, || {
                this.update_in(cx, |this, window, cx| {
                    // Checked first: the tick takes the update.
                    let updated = this.update_waiting();
                    this.tick(window, cx);
                    Report {
                        active: this.active,
                        busy: updated || this.tick_busy(),
                    }
                })
                .ok()
            })
            .await;
        })
    }

    /// Keystrokes are observed for every window; only this one's wake it.
    pub(super) fn wake_tick_on_keys(window: &Window, cx: &mut Context<Self>) -> Subscription {
        let id = window.window_handle().window_id();
        cx.observe_keystrokes(move |this, _, window, _| {
            if window.window_handle().window_id() == id {
                this.wake_tick();
            }
        })
    }

    /// Marks activity, so a quiet window ticks at once and keeps its fast
    /// pace for a while. Never blocks: one pending wake is enough.
    pub(crate) fn wake_tick(&self) {
        let _ = self.tick_wake.try_send(());
    }

    /// Whether a terminal update is waiting to be taken.
    pub(super) fn update_waiting(&self) -> bool {
        self.endpoints
            .iter()
            .any(|endpoint| endpoint.connection.has_update())
            || self.group_terminals_updated()
    }

    /// Whether something in progress needs the fast pace: an input-driven
    /// timer (drag, selection autoscroll, resize settle, hover dwell,
    /// flash) or a dialog or job the user waits on, whose worker does not
    /// wake the window when it finishes.
    pub(super) fn tick_busy(&self) -> bool {
        let input = self.selection_follow.active()
            || self.scrollbar_drag.is_some()
            || self.split_drag.is_some()
            || self.tab_drag.is_some()
            || self.pending_resize.is_some()
            || self.hover.as_ref().is_some_and(|hover| hover.moved)
            || self.flash.is_some();
        let waiting = self.menu.page.is_some()
            || self.menu.palette.is_some()
            || self.find.is_some()
            || self.copy_mode.is_some()
            || self.file_transfer.is_some()
            || self.teleport.is_some()
            || self.teleport_follow.is_some()
            || self.pane_carry.is_some()
            || self.fan_out.is_some()
            || self.worktree_script.is_some()
            || self.dispatch_job.is_some()
            || self.editor_open.is_some()
            || self.tool_tab.is_some()
            || self.removal.is_some()
            || !self.pending_images.is_empty();
        input || waiting
    }
}
