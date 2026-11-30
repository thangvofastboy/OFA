#![allow(clippy::unwrap_used)]
use super::*;
use crate::dependencies::Report;
use core::prelude::v1::test;
use gpui::{TestAppContext, px, size};

mod background;

fn tool(id: &'static str, command: Option<&str>) -> Missing {
    Missing {
        id,
        name: id,
        why: "Why it matters.",
        need: Need::Optional,
        command: command.map(str::to_owned),
        url: Some("https://example.com"),
    }
}

fn report() -> Report {
    Report {
        herdr: None,
        plugins: Vec::new(),
        missing: vec![tool("git", Some("brew install git")), tool("gh", None)],
    }
}

#[gpui::test]
fn an_install_button_needs_a_command_and_a_page_button_needs_a_link(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        crate::bind_keys(cx);
        let mut view = crate::sidebar::layout_tests::fixture_window(window, cx);
        view.dependencies.report = Some(report());
        view
    });
    cx.simulate_resize(size(px(900.), px(700.)));
    cx.update(|window, cx| {
        view.update(cx, |v, cx| v.open_dependencies(window, cx));
        window.draw(cx).clear(cx);
    });
    assert!(cx.debug_bounds("dependencies-dialog").is_some());
    assert!(cx.debug_bounds("tool-install-git").is_some());
    assert!(cx.debug_bounds("tool-install-gh").is_none());
    assert!(cx.debug_bounds("tool-page-gh").is_some());
    assert!(cx.debug_bounds("tool-ignore-gh").is_some());
    assert!(cx.debug_bounds("dependencies-later").is_some());
}

#[gpui::test]
fn ignored_tools_are_left_out_of_the_list(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(|window, cx| {
        let mut view = crate::sidebar::layout_tests::fixture_window(window, cx);
        view.dependencies.report = Some(report());
        view
    });
    view.update(cx, |v, _| {
        assert_eq!(v.visible_missing().len(), 2);
        v.config.ignored_tools.push("gh".into());
        let ids: Vec<_> = v.visible_missing().iter().map(|tool| tool.id).collect();
        assert_eq!(ids, ["git"]);
    });
}
