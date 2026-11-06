use super::*;

/// With the header, menu bar, and status bar gone, zen mode still draws a
/// button that leaves it, and clicking it brings the chrome back.
#[gpui::test]
fn the_exit_button_shows_only_in_zen_and_leaves_it(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    assert!(!drawn(cx, "zen-exit"));

    run(&view, Command::ToggleZenMode, cx);
    let button = cx.debug_bounds("zen-exit").unwrap();
    cx.simulate_click(button.center(), gpui::Modifiers::none());
    draw(cx);
    assert!(view.read_with(cx, |view, _| !view.zen_active()));
    assert!(!drawn(cx, "zen-exit"));
    assert!(header_drawn(cx));
}
