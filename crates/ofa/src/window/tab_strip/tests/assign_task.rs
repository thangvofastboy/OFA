use super::*;
use crate::controls::Command;
use crate::sidebar::layout_tests::{fixture_window, full_draw, snapshot};

fn window(cx: &mut TestAppContext) -> (Entity<HerdrWindow>, &mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = fixture_window(window, cx);
        let mut shown = snapshot(4);
        shown.focused_workspace_id = Some("w0".into());
        shown.focused_tab_id = Some("t0".into());
        view.live.snapshot = Some(Arc::new(shown));
        view
    });
    cx.simulate_resize(size(px(1000.), px(600.)));
    draw(cx);
    (view, cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
}

#[gpui::test]
fn the_button_sits_before_the_split_button(cx: &mut TestAppContext) {
    let (_, cx) = window(cx);
    let assign = cx.debug_bounds("assign-task").unwrap();
    let new_tab = cx.debug_bounds("new-tab").unwrap();
    let split = cx.debug_bounds("split-editor").unwrap();
    assert!(new_tab.right() <= assign.left(), "{new_tab:?} {assign:?}");
    assert!(
        (split.left() - assign.right()).abs() <= px(0.5),
        "{assign:?} {split:?}"
    );
    if let Some(room) = cx.debug_bounds("strip-titlebar-room") {
        assert!(room.right() <= assign.left() + px(0.5), "{room:?}");
    }
}

#[gpui::test]
fn only_the_rightmost_group_draws_the_button(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.command(Command::SplitEditor, window, cx)
        })
    });
    draw(cx);
    assert!(cx.debug_bounds("g1-split-editor").is_some());
    assert!(cx.debug_bounds("assign-task").is_none());
    assert!(cx.debug_bounds("g1-assign-task").is_some());
}

/// The fixture's host is a bare socket, which the orchestrator refuses, so
/// its flash shows that the click reached `Command::AssignTask`.
#[gpui::test]
fn clicking_the_button_asks_for_the_orchestrator(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    let button = cx.debug_bounds("assign-task").unwrap();
    cx.simulate_click(button.center(), Modifiers::none());
    draw(cx);
    let flash = view.read_with(cx, |view, _| {
        view.flash.as_ref().map(|(flash, _)| flash.text.clone())
    });
    assert_eq!(
        flash.as_deref(),
        Some("The orchestrator needs a local or SSH host")
    );
}

#[gpui::test]
fn a_narrow_crowded_strip_keeps_the_button_in_the_window(cx: &mut TestAppContext) {
    let (_, cx) = crowded(cx, false);
    cx.simulate_resize(size(px(500.), px(600.)));
    draw(cx);
    let button = cx.debug_bounds("assign-task").unwrap();
    assert!(button.size.width == px(30.), "{button:?}");
    assert!(
        button.left() >= px(0.) && button.right() <= px(500.),
        "{button:?}"
    );
}
