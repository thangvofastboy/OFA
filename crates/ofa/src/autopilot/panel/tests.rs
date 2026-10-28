#![allow(clippy::unwrap_used)]

use super::*;
use core::prelude::v1::test;
use gpui::{TestAppContext, px, size};

#[gpui::test]
fn the_window_shows_the_mode_and_an_empty_queue(cx: &mut TestAppContext) {
    let (_panel, cx) = cx.add_window_view(|_, cx| {
        Panel::new(Theme::default(), crate::config::Config::default().ui, cx)
    });
    cx.simulate_resize(size(px(760.), px(620.)));
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
    for selector in [
        "autopilot-mode",
        "autopilot-status",
        "autopilot-section-count",
    ] {
        assert!(cx.debug_bounds(selector).is_some(), "no {selector}");
    }
    // Nothing waits, so there is nothing to approve or reject.
    assert!(cx.debug_bounds("autopilot-row").is_none());
}
