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

#[gpui::test]
fn with_zoom_per_tab_each_tab_gets_its_size_back(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    view.update(cx, |view, cx| {
        view.config.input.zoom_per_tab = true;
        let mut shown = snapshot(1);
        shown.focused_tab_id = Some("t0".into());
        view.live.snapshot = Some(shown.into());
        let base = view.configured_terminal_size;
        let tab = view
            .live
            .snapshot
            .as_ref()
            .and_then(|snapshot| snapshot.focused_tab_id.clone())
            .unwrap();
        view.set_terminal_font_size(base + 4., cx);
        // Another tab shows the configured size; coming back restores this one's.
        view.follow_tab_zoom("elsewhere", cx);
        assert_eq!(view.config.terminal.size, base);
        view.follow_tab_zoom(&tab, cx);
        assert_eq!(view.config.terminal.size, base + 4.);
    });
}
