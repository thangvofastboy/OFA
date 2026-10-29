use super::*;
use gpui::{Modifiers, ScrollDelta, ScrollEvent, point};

fn ctrl_notch(lines: f32, control: bool) -> ScrollEvent {
    ScrollEvent {
        delta: ScrollDelta::Lines(point(0., lines)),
        modifiers: Modifiers {
            control,
            ..Modifiers::default()
        },
        ..ScrollEvent::default()
    }
}

fn wheel(view: &gpui::Entity<HerdrWindow>, event: ScrollEvent, cx: &mut gpui::VisualTestContext) {
    cx.update(|window, cx| view.update(cx, |view, cx| view.scroll_wheel(&event, window, cx)));
}

#[gpui::test]
fn ctrl_and_the_wheel_step_the_terminal_font_size(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    let start = view.read_with(cx, |view, _| view.config.terminal.size);
    wheel(&view, ctrl_notch(2., true), cx);
    view.read_with(cx, |view, _| {
        assert_eq!(view.config.terminal.size, start + 2.);
    });
    wheel(&view, ctrl_notch(-1., true), cx);
    // A plain wheel scrolls, leaving the size alone.
    wheel(&view, ctrl_notch(3., false), cx);
    view.read_with(cx, |view, _| {
        assert_eq!(view.config.terminal.size, start + 1.);
    });
}

#[gpui::test]
fn the_setting_turns_ctrl_scroll_zoom_off(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    let start = view.update(cx, |view, _| {
        view.config.input.ctrl_scroll_zoom = false;
        view.config.terminal.size
    });
    wheel(&view, ctrl_notch(2., true), cx);
    view.read_with(cx, |view, _| assert_eq!(view.config.terminal.size, start));
}
