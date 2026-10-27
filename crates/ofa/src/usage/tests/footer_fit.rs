use super::*;
use crate::config::status_bar::Detail;
use crate::sidebar::layout_tests::{fixture_window, full_draw};
use gpui::{Bounds, Pixels, TestAppContext, px, size};

const SERVICES: [&str; 6] = ["grok", "claude", "codex", "copilot", "kimi", "cursor"];

const SELECTORS: [&str; 6] = [
    "usage-grok",
    "usage-claude",
    "usage-codex",
    "usage-copilot",
    "usage-kimi",
    "usage-cursor",
];

fn readings() -> Vec<Reading> {
    SERVICES
        .iter()
        .enumerate()
        .map(|(index, id)| Reading {
            provider: provider(id),
            report: Some(report(provider(id), 90. - index as f64 * 10.)),
            error: None,
            access: None,
        })
        .collect()
}

fn visible(cx: &mut gpui::VisualTestContext) -> Vec<&'static str> {
    let row = cx.debug_bounds("usage").unwrap();
    SERVICES
        .into_iter()
        .zip(SELECTORS)
        .filter(|(_, selector)| {
            cx.debug_bounds(selector)
                .is_some_and(|segment| contained(row, segment))
        })
        .map(|(id, _)| id)
        .collect()
}

fn contained(outer: Bounds<Pixels>, inner: Bounds<Pixels>) -> bool {
    inner.left() >= outer.left()
        && inner.right() <= outer.right()
        && inner.top() >= outer.top()
        && inner.bottom() <= outer.bottom()
}

#[gpui::test]
fn the_footer_shows_one_provider_that_fits_and_follows_resize(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = fixture_window(window, cx);
        view.live.status = crate::state::ConnectionStatus::Connected;
        view.config.usage.show = true;
        view.usage.host = Some(super::super::Host::Local);
        view.usage.entries.insert(
            super::super::Host::Local,
            super::super::Entry {
                readings: readings(),
                ..Default::default()
            },
        );
        view
    });
    // One segment: the provider closest to its limit, which is the first one.
    cx.simulate_resize(size(px(1800.), px(600.)));
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    assert_eq!(visible(cx), SERVICES[..1]);

    cx.simulate_resize(size(px(1000.), px(600.)));
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    assert_eq!(visible(cx), SERVICES[..1]);
    let row = cx.debug_bounds("usage").unwrap();
    assert!(contained(row, cx.debug_bounds("usage-grok").unwrap()));
    cx.run_until_parked();
    cx.simulate_keystrokes("down");
    let bar = cx.debug_bounds("connection-status").unwrap();
    for id in [
        "usage-refresh",
        "status-theme",
        "status-keybinds",
        "report-issue",
        "status-version",
    ] {
        assert!(contained(bar, cx.debug_bounds(id).unwrap()), "{id}");
    }

    view.update(cx, |view, cx| {
        view.usage.choose(provider("codex"));
        cx.notify();
    });
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    assert_eq!(visible(cx), ["codex"]);
    let selected = cx.debug_bounds("usage-codex").unwrap();
    assert_eq!(selected.left(), cx.debug_bounds("usage").unwrap().left());

    view.update(cx, |view, cx| {
        view.config.status_bar.usage = Detail::Compact;
        cx.notify();
    });
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    assert_eq!(visible(cx), ["codex"]);

    let position = cx.debug_bounds("usage-codex").unwrap().center();
    cx.simulate_mouse_down(
        position,
        gpui::MouseButton::Left,
        gpui::Modifiers::default(),
    );
    cx.simulate_mouse_up(
        position,
        gpui::MouseButton::Left,
        gpui::Modifiers::default(),
    );
    cx.update(|window, cx| {
        full_draw(window, cx).clear(cx);
        let view = view.read(cx);
        assert_eq!(
            view.menu.page,
            Some(crate::menu::Page::Usage(provider("codex")))
        );
        assert!(view.menu.focus.is_focused(window));
    });
}
