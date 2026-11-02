//! A Claude read that fails before it ever had numbers still shows: the
//! status bar marks it rather than going empty, and the panel still lists
//! claude-swap's profiles, which are read from their own files.
use super::*;
use crate::sidebar::layout_tests::{fixture_window, full_draw};
use gpui::{TestAppContext, px, size};

fn failed(id: &str) -> Reading {
    Reading {
        provider: provider(id),
        report: None,
        error: Some("HTTP 401".into()),
        access: None,
    }
}

#[test]
fn failed_reads_fill_the_bar_only_while_nothing_has_numbers() {
    let mut entry = super::super::Entry {
        readings: vec![failed("claude")],
        ..Default::default()
    };
    let ids = |entry: &super::super::Entry| {
        entry
            .headline(None)
            .iter()
            .map(|reading| reading.provider.id())
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&entry), ["claude"]);
    entry.readings.push(Reading {
        provider: provider("codex"),
        report: Some(report(provider("codex"), 10.)),
        error: None,
        access: None,
    });
    assert_eq!(ids(&entry), ["codex"]);
}

#[gpui::test]
fn a_failed_claude_read_is_marked_and_keeps_its_profiles(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = fixture_window(window, cx);
        view.live.status = crate::state::ConnectionStatus::Connected;
        view.config.usage.show = true;
        view.usage.host = Some(super::super::Host::Local);
        view.usage.entries.insert(
            super::super::Host::Local,
            super::super::Entry {
                readings: vec![failed("claude")],
                ..Default::default()
            },
        );
        view
    });
    cx.simulate_resize(size(px(1400.), px(700.)));
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("usage-claude").is_some());
    assert!(cx.debug_bounds("usage-claude-error").is_some());

    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.menu.page = Some(crate::menu::Page::Usage(provider("claude")));
            view.menu.swap_profiles = vec![crate::claude_swap::Profile {
                name: "work".into(),
                ..Default::default()
            }];
            cx.notify();
        })
    });
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("usage-panel").is_some());
    assert!(cx.debug_bounds("swap-profiles").is_some());
}
