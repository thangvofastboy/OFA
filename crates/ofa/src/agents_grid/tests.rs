#![allow(clippy::expect_used, clippy::unwrap_used)]

mod keys;
mod layout;
mod order;
mod page;
mod refresh;

use super::TileKey;
use crate::{
    HerdrWindow,
    browser::TabId,
    controls::Command,
    sidebar::layout_tests::{fixture_window, full_draw, snapshot},
    state::ConnectionStatus,
};
use gpui::{Entity, VisualTestContext};
use std::sync::Arc;

fn key(endpoint: &str, pane: &str) -> TileKey {
    TileKey {
        endpoint: endpoint.into(),
        pane: pane.into(),
    }
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
}

/// A connected fixture showing tab `t0` of workspace `w0`, with agent `p0`
/// there and `p1` in workspace `w1`. Its socket has no API beside it, so
/// nothing here ever reads a daemon.
fn window(cx: &mut gpui::TestAppContext) -> (Entity<HerdrWindow>, &mut VisualTestContext) {
    cx.add_window_view(|window, cx| {
        let mut view = fixture_window(window, cx);
        let mut shown = snapshot(2);
        shown.focused_workspace_id = Some("w0".into());
        shown.focused_tab_id = Some("t0".into());
        view.live.snapshot = Some(Arc::new(shown));
        view.live.status = ConnectionStatus::Connected;
        view
    })
}

fn open(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    run(view, cx, Command::AgentsGrid);
}

fn run(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext, command: Command) {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.command(command, window, cx));
    });
    draw(cx);
}

fn poll(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext, foreground: bool) {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.poll_agents_grid_when(foreground, window, cx);
        });
    });
}

/// The only grid page's tab.
fn page_id(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> TabId {
    view.read_with(cx, |view, _| {
        let mut ids = view.agents_grid.pages.keys();
        let id = *ids.next().unwrap();
        assert!(ids.next().is_none());
        id
    })
}

fn edit_snapshot(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    edit: impl FnOnce(&mut herdr_client::protocol::ClientShellSnapshot),
) {
    view.update(cx, |view, _| {
        let mut snapshot = (**view.live.snapshot.as_ref().unwrap()).clone();
        edit(&mut snapshot);
        view.live.snapshot = Some(Arc::new(snapshot));
    });
}
