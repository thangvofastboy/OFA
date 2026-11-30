//! The strip marks the item whose drawer is open.
#![allow(clippy::unwrap_used)]
use super::*;
use crate::sidebar::layout_tests::{fixture_window, full_draw};
use core::prelude::v1::test;

/// Every item that opens in the orchestrator popup.
fn orchestrator_items() -> impl Iterator<Item = Item> {
    Item::ALL.iter().copied().filter(|&item| {
        drawer_width(item).is_some() && !matches!(item, Item::Claude | Item::Cleanup)
    })
}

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

fn active(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Option<Item> {
    cx.update(|_, cx| view.read(cx).active_item())
}

#[gpui::test]
fn each_orchestrator_item_lights_itself(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    assert_eq!(active(&view, cx), None);
    for item in orchestrator_items() {
        click(&view, item, cx);
        assert_eq!(active(&view, cx), Some(item), "{item:?}");
    }
}

#[gpui::test]
fn closing_by_any_path_clears_the_item(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);

    // The close button and Escape both end in `close_orchestrator_popup`.
    click(&view, Item::Notes, cx);
    cx.update(|window, cx| view.update(cx, |view, cx| view.close_orchestrator_popup(window, cx)));
    assert_eq!(active(&view, cx), None);

    // The scrim.
    click(&view, Item::Notes, cx);
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    let scrim = cx.debug_bounds("orchestrator-popup-scrim").unwrap();
    cx.simulate_click(scrim.origin + point(px(4.), px(4.)), Modifiers::default());
    assert_eq!(active(&view, cx), None);

    // Full screen turns the popup into a tab.
    click(&view, Item::Notes, cx);
    cx.update(|window, cx| view.update(cx, |view, cx| view.orchestrator_popup_full(window, cx)));
    assert_eq!(active(&view, cx), None);

    // The right-bar toggle of Clean up and Claude closes the popup.
    click(&view, Item::Notes, cx);
    click(&view, Item::Cleanup, cx);
    assert_eq!(active(&view, cx), Some(Item::Cleanup));
    click(&view, Item::Notes, cx);
    assert_eq!(active(&view, cx), Some(Item::Notes));
    click(&view, Item::Claude, cx);
    assert_eq!(active(&view, cx), Some(Item::Claude));
    click(&view, Item::Claude, cx);
    assert_eq!(active(&view, cx), None);
}

#[gpui::test]
fn opening_another_drawer_moves_the_item(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    click(&view, Item::Notes, cx);
    click(&view, Item::Companies, cx);
    assert_eq!(active(&view, cx), Some(Item::Companies));
    click(&view, Item::Claude, cx);
    assert_eq!(active(&view, cx), Some(Item::Claude));
    click(&view, Item::Linear, cx);
    assert_eq!(active(&view, cx), Some(Item::Linear));
    assert!(cx.update(|_, cx| view.read(cx).claude_drawer.is_none()));
}

#[gpui::test]
fn the_same_item_reopened_stays_lit(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    click(&view, Item::Notes, cx);
    click(&view, Item::Notes, cx);
    assert_eq!(active(&view, cx), Some(Item::Notes));
}

#[gpui::test]
fn a_popup_that_never_opened_lights_nothing(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    // No workspace to host it.
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            if let Some(snapshot) = view.live.snapshot.as_mut() {
                std::sync::Arc::make_mut(snapshot).focused_workspace_id = None;
            }
        })
    });
    click(&view, Item::Notes, cx);
    assert!(cx.update(|_, cx| view.read(cx).orchestrator_popup.is_none()));
    assert_eq!(active(&view, cx), None);
}

#[gpui::test]
fn the_active_button_keeps_its_size_and_shows_a_bar(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    let idle = cx.debug_bounds(Item::Notes.id()).unwrap();
    click(&view, Item::Notes, cx);
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    let lit = cx.debug_bounds(Item::Notes.id()).unwrap();
    assert_eq!(lit.size, idle.size);
    assert_eq!(lit.size, size(px(WIDTH), px(WIDTH)));
    let bar = cx.debug_bounds("right-bar-active").unwrap();
    assert_eq!(bar.left(), lit.left());
    assert_eq!(bar.size.width, px(2.));
    assert_eq!(bar.size.height, lit.size.height);
}

#[gpui::test]
fn the_same_item_opened_from_another_workspace_stays_lit(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    click(&view, Item::Notes, cx);
    let first = cx.update(|_, cx| view.read(cx).orchestrator_popup).unwrap();
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            if let Some(snapshot) = view.live.snapshot.as_mut() {
                std::sync::Arc::make_mut(snapshot).focused_workspace_id = Some("w1".into());
            }
        })
    });
    click(&view, Item::Notes, cx);
    // The first workspace's popup gave way, which cleared the field; the
    // new one set it again once it had opened.
    let second = cx.update(|_, cx| view.read(cx).orchestrator_popup).unwrap();
    assert_ne!(second.tab(), first.tab());
    assert_eq!(active(&view, cx), Some(Item::Notes));
}

#[gpui::test]
fn a_popup_whose_tab_is_gone_lights_nothing(cx: &mut TestAppContext) {
    let (view, cx) = drawer_window(cx);
    click(&view, Item::Notes, cx);
    assert_eq!(active(&view, cx), Some(Item::Notes));
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            if let Some(popup) = view.orchestrator_popup {
                view.orchestrators.remove(&popup.tab());
            }
        })
    });
    assert_eq!(active(&view, cx), None);
}
