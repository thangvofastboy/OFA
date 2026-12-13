//! The right bar opens its pages in the drawer rather than as tabs, each as
//! wide as its page needs, and only Close shuts the drawer (clicking the scrim keeps it open).
use super::*;
use crate::{
    browser::Store,
    config::RightBarItem as Item,
    orchestrator::MAX_POPUP_WIDTH,
    sidebar::layout_tests::{fixture_window, full_draw},
    window::right_bar::drawer_width,
};
use core::prelude::v1::test;

#[test]
fn no_drawer_is_wider_than_the_limit() {
    for item in Item::ALL {
        if let Some(width) = drawer_width(*item) {
            assert!(width > 0. && width <= MAX_POPUP_WIDTH, "{item:?} {width}");
        }
    }
    assert!(drawer_width(Item::Notes) < drawer_width(Item::Companies));
}

/// A window whose focused workspace can run the orchestrator, on a folder
/// that does not exist so nothing is read.
fn drawer_window(cx: &mut TestAppContext) -> (Entity<HerdrWindow>, &mut VisualTestContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.config.right_bar.show = true;
            view.endpoints[0].connection.target = herdr_client::ConnectTarget::Local;
            if let Some(snapshot) = view.live.snapshot.as_mut() {
                let snapshot = std::sync::Arc::make_mut(snapshot);
                snapshot.focused_workspace_id = Some("w0".into());
                for workspace in &mut snapshot.workspaces {
                    workspace.new_workspace_cwd = "/nonexistent/drawer-test".into();
                }
            }
        })
    });
    (view, cx)
}

fn click(view: &Entity<HerdrWindow>, item: Item, cx: &mut VisualTestContext) {
    cx.update(|window, cx| view.update(cx, |view, cx| view.right_bar_click(item, window, cx)));
}

#[gpui::test]
fn right_bar_pages_open_in_one_drawer_sized_to_the_page(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    click(&view, Item::Notes, cx);
    let popup = cx.update(|_, cx| view.read(cx).orchestrator_popup);
    let Some(popup) = popup else {
        panic!("Notes opened no drawer");
    };
    assert_eq!(Some(popup.width()), drawer_width(Item::Notes));
    // Its tab stays out of the strip: the drawer is not a new tab.
    assert_eq!(
        cx.update(|_, cx| view.read(cx).popup_hidden_tab()),
        Some(popup.tab())
    );
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    let (Some(panel), Some(scrim)) = (
        cx.debug_bounds("orchestrator-popup"),
        cx.debug_bounds("orchestrator-popup-scrim"),
    ) else {
        panic!("the drawer did not draw");
    };
    let viewport = cx.update(|window, _| window.viewport_size());
    // Full height and no wider than its page; the dimmed window stops at
    // the right bar, which stays usable. The panel may still be sliding in,
    // so its edge is not compared.
    assert_eq!(panel.size.height, viewport.height);
    assert_eq!(panel.top(), px(0.));
    assert_eq!(scrim.right(), viewport.width - px(40.));
    assert!(panel.size.width <= scrim.size.width * MAX_POPUP_WIDTH + px(1.));

    // Another page replaces it in the same drawer, at that page's width.
    click(&view, Item::Companies, cx);
    let again = cx.update(|_, cx| view.read(cx).orchestrator_popup);
    assert_eq!(again.map(|popup| popup.tab()), Some(popup.tab()));
    assert_eq!(again.map(|popup| popup.width()), Some(MAX_POPUP_WIDTH));

    // Clicking outside on the dimmed scrim keeps the drawer open; only Close shuts it.
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    let Some(scrim) = cx.debug_bounds("orchestrator-popup-scrim") else {
        panic!("no scrim");
    };
    cx.simulate_click(scrim.origin + point(px(4.), px(4.)), Modifiers::default());
    cx.update(|_, cx| {
        assert!(view.read(cx).orchestrator_popup.is_some());
    });
    let Some(close) = cx.debug_bounds("orchestrator-popup-close") else {
        panic!("no close");
    };
    cx.simulate_click(close.center(), Modifiers::default());
    cx.update(|_, cx| {
        assert!(view.read(cx).orchestrator_popup.is_none());
        assert!(Store::update(cx, |store| store.get(popup.tab()).is_none()));
    });
}

#[gpui::test]
fn full_screen_turns_the_drawer_into_its_tab(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    click(&view, Item::Project, cx);
    let Some(popup) = cx.update(|_, cx| view.read(cx).orchestrator_popup) else {
        panic!("Project opened no drawer");
    };
    assert_eq!(Some(popup.width()), drawer_width(Item::Project));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.orchestrator_popup_full(window, cx));
    });
    cx.update(|_, cx| {
        assert!(view.read(cx).orchestrator_popup.is_none());
        assert!(Store::update(cx, |store| store.get(popup.tab()).is_some()));
    });
}
