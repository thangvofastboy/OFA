#![allow(clippy::unwrap_used)]

use super::*;
use crate::sidebar::layout_tests::{fixture_window, snapshot};

#[gpui::test]
fn a_branch_is_found_on_the_endpoint_that_shows_it(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(fixture_window);
    view.update(cx, |view, _| {
        let snapshot_ref = std::sync::Arc::make_mut(view.live.snapshot.as_mut().unwrap());
        snapshot_ref.workspaces = snapshot(7).workspaces;
        let id = view.endpoints[view.selected_endpoint].id.clone();
        assert_eq!(view.workspace_on("develop"), Some((id, "w3".to_owned())));
        assert_eq!(view.workspace_on("no-such-branch"), None);
    });
}

#[gpui::test]
fn nothing_is_shown_without_a_main_window(cx: &mut gpui::TestAppContext) {
    cx.update(|cx| {
        assert!(!show_work(Some("develop"), cx));
        assert!(!show_work(None, cx));
    });
}
