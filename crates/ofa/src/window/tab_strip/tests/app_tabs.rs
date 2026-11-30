//! The app interface's tabs: pills with room around them, where the
//! terminal interface draws cells edge to edge.
use super::*;

fn drawn_tabs(
    interface: crate::config::Interface,
    cx: &mut TestAppContext,
) -> &mut VisualTestContext {
    let (_view, cx) = cx.add_window_view(move |window, cx| {
        let mut view = crate::sidebar::layout_tests::fixture_window(window, cx);
        let mut snapshot: herdr_client::protocol::ClientShellSnapshot = serde_json::from_str(
            include_str!("../../../../../herdr-protocol/tests/fixtures/endpoint-snapshot-v1.json"),
        )
        .unwrap();
        let mut second = snapshot.tabs[0].clone();
        second.tab_id = "second".into();
        second.focused = false;
        snapshot.tabs.push(second);
        view.live.snapshot = Some(Arc::new(snapshot));
        view.config.interface = interface;
        view
    });
    cx.simulate_resize(size(px(1600.), px(600.)));
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
    });
    cx
}

fn tab_and_next(
    interface: crate::config::Interface,
    cx: &mut TestAppContext,
) -> (Bounds<Pixels>, Bounds<Pixels>) {
    let cx = drawn_tabs(interface, cx);
    (
        cx.debug_bounds("tab-w1:t1").unwrap(),
        cx.debug_bounds("tab-second").unwrap(),
    )
}

#[gpui::test]
fn app_tabs_stand_apart_where_terminal_tabs_touch(cx: &mut TestAppContext) {
    use crate::config::Interface;
    let (tab, next) = tab_and_next(Interface::Terminal, cx);
    assert_eq!(next.left(), tab.right(), "cells edge to edge");
    let (pill, after) = tab_and_next(Interface::App, cx);
    assert!(after.left() > pill.right(), "room between pills");
    assert!(pill.size.height < tab.size.height, "room above and below");
}

#[gpui::test]
fn app_tab_accent_sits_on_top_inside_the_curve(cx: &mut TestAppContext) {
    let cx = drawn_tabs(crate::config::Interface::App, cx);
    let tab = cx.debug_bounds("tab-w1:t1").unwrap();
    let accent = cx.debug_bounds("tab-accent").unwrap();
    assert_eq!(accent.top(), tab.top());
    assert_eq!(accent.size.height, px(2.));
    assert_eq!(accent.left(), tab.left() + px(APP_TAB_RADIUS));
    assert_eq!(accent.right(), tab.right() - px(APP_TAB_RADIUS));
}

#[gpui::test]
fn terminal_tab_accent_stays_on_the_bottom_edge(cx: &mut TestAppContext) {
    let cx = drawn_tabs(crate::config::Interface::Terminal, cx);
    let tab = cx.debug_bounds("tab-w1:t1").unwrap();
    let accent = cx.debug_bounds("tab-accent").unwrap();
    assert_eq!(accent.bottom(), tab.bottom());
    assert_eq!(accent.left(), tab.left());
    // The tab's right rule is a border, outside the overlay's box.
    assert!(tab.right() - accent.right() <= px(1.));
}
