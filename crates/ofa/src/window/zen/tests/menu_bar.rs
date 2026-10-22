use super::*;

/// The setting hides the Linux menu bar in normal mode; no other platform
/// draws one in the window.
#[gpui::test]
fn hide_menu_bar_removes_the_bar_from_the_window(cx: &mut TestAppContext) {
    let (view, cx) = window(cx);
    assert_eq!(drawn(cx, "application-menu-bar"), cfg!(target_os = "linux"));

    view.update(cx, |view, cx| {
        view.config.hide_menu_bar = true;
        cx.notify();
    });
    draw(cx);
    assert!(!drawn(cx, "application-menu-bar"));

    view.update(cx, |view, cx| {
        view.config.hide_menu_bar = false;
        cx.notify();
    });
    draw(cx);
    assert_eq!(drawn(cx, "application-menu-bar"), cfg!(target_os = "linux"));
}
