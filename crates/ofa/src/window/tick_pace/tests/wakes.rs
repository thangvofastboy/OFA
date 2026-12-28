//! What wakes a real window's tick, and what keeps it at the fast pace.

use super::*;
use crate::sidebar::layout_tests::fixture_window;
use gpui::{Entity, ParentElement as _, VisualTestContext, point, px};

fn window_with_wake(
    cx: &mut gpui::TestAppContext,
) -> (
    Entity<HerdrWindow>,
    &mut VisualTestContext,
    async_channel::Receiver<()>,
) {
    let (view, cx) = cx.add_window_view(fixture_window);
    let (wake, woken) = async_channel::bounded(1);
    view.update(cx, |view, _| view.tick_wake = wake);
    cx.run_until_parked();
    (view, cx, woken)
}

/// Only the waker: no terminal under the pointer to note input itself.
struct PointerOnly(async_channel::Sender<()>);

impl gpui::Render for PointerOnly {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        gpui::div().size_full().child(pointer_waker(self.0.clone()))
    }
}

#[gpui::test]
fn pointer_input_anywhere_wakes_the_tick(cx: &mut gpui::TestAppContext) {
    let (wake, woken) = async_channel::bounded(1);
    let (_view, cx) = cx.add_window_view(|_, _| PointerOnly(wake));
    cx.run_until_parked();
    cx.simulate_mouse_move(point(px(40.), px(40.)), None, gpui::Modifiers::none());
    assert!(woken.try_recv().is_ok(), "a pointer move wakes the tick");
    cx.simulate_mouse_down(
        point(px(40.), px(40.)),
        gpui::MouseButton::Left,
        gpui::Modifiers::none(),
    );
    assert!(woken.try_recv().is_ok(), "a click wakes the tick");
}

#[gpui::test]
fn a_keystroke_in_the_window_wakes_the_tick(cx: &mut gpui::TestAppContext) {
    let (view, cx, woken) = window_with_wake(cx);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view._keystrokes = HerdrWindow::wake_tick_on_keys(window, cx);
        });
    });
    let _ = woken.try_recv();
    cx.simulate_keystrokes("a");
    assert!(woken.try_recv().is_ok(), "a keystroke wakes the tick");
}

#[gpui::test]
fn terminal_input_wakes_the_tick(cx: &mut gpui::TestAppContext) {
    let (view, cx, woken) = window_with_wake(cx);
    view.update(cx, |view, _| view.note_input());
    assert!(woken.try_recv().is_ok());
}

#[gpui::test]
fn an_idle_window_is_not_busy_once_its_update_is_taken(cx: &mut gpui::TestAppContext) {
    let (view, cx, _woken) = window_with_wake(cx);
    // The first tick also starts the fixture's connection attempt, whose
    // failure is the next update; the one after takes it.
    for _ in 0..2 {
        cx.update(|window, cx| view.update(cx, |view, cx| view.tick(window, cx)));
    }
    view.read_with(cx, |view, _| {
        assert!(!view.update_waiting());
        assert!(!view.tick_busy());
    });
}

#[gpui::test]
fn an_animation_or_a_drag_keeps_the_window_busy(cx: &mut gpui::TestAppContext) {
    let (view, cx, _woken) = window_with_wake(cx);
    view.update(cx, |view, _| {
        view.flash = Some((crate::window::Flash::success("Copied"), Instant::now()));
        assert!(view.tick_busy(), "a flash fading out");
        view.flash = None;
        view.pending_resize = Some((view.options, Instant::now()));
        assert!(view.tick_busy(), "a resize settling");
        view.pending_resize = None;
        assert!(!view.tick_busy());
    });
}

#[gpui::test]
fn a_daemon_update_keeps_the_window_busy(cx: &mut gpui::TestAppContext) {
    let (view, cx, _woken) = window_with_wake(cx);
    view.update(cx, |view, _| {
        view.endpoints[0].connection.inbox.lock().unwrap().dirty = true;
        assert!(view.update_waiting());
    });
}

#[gpui::test]
fn the_window_mounts_the_pointer_waker(cx: &mut gpui::TestAppContext) {
    let (view, cx, woken) = window_with_wake(cx);
    // Draw again so the root holds the new sender.
    view.update(cx, |_, cx| cx.notify());
    cx.run_until_parked();
    while woken.try_recv().is_ok() {}
    cx.simulate_mouse_move(point(px(300.), px(5.)), None, gpui::Modifiers::none());
    assert!(
        woken.try_recv().is_ok(),
        "pointer motion over the window wakes it"
    );
}
