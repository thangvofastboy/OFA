//! The footer offers Undo once a preference was written, and not before.
//! Clicking it writes the real overrides file, so only its showing is
//! tested here; `config::revert` tests the write itself.
use super::*;
use crate::config::{Config, preferences::Preference};

#[gpui::test]
fn undo_shows_after_a_write(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    cx.simulate_resize(size(px(960.), px(900.)));
    let draw = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    };
    draw(cx);
    assert!(cx.debug_bounds("settings-footer-undo").is_none());
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config-gpui.local.toml");
    let revert =
        Config::save_preference_revertible_path(Preference::SmoothScroll(false), &path).unwrap();
    view.update(cx, |view, cx| {
        *view.controls.revert.lock().unwrap() = Some(revert);
        cx.notify();
    });
    draw(cx);
    assert!(cx.debug_bounds("settings-footer-undo").is_some());
}
