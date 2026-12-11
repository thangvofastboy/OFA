#![allow(clippy::unwrap_used)]

use super::*;
use crate::agent_favorites::Sets;
use crate::sidebar::favorites::partition_favorites;
use std::sync::Arc;

#[test]
fn partition_favorites_preserves_relative_order_in_both_buckets() {
    let items = vec![("a", false), ("b", true), ("c", false), ("d", true)];
    let (favs, rest) = partition_favorites(items, |item| item.1);
    assert_eq!(favs, vec![("b", true), ("d", true)]);
    assert_eq!(rest, vec![("a", false), ("c", false)]);
}

#[gpui::test]
fn favorite_agents_pin_first_with_heading_and_step_order_matches_paint(
    cx: &mut gpui::TestAppContext,
) {
    let mut snap = layout_tests::snapshot(3);
    snap.agents = vec![
        serde_json::from_value(serde_json::json!({
            "pane_id": "w0:p1", "workspace_id": "w0", "tab_id": "t0",
            "name": "alpha", "display_agent": "Claude Code", "agent": "claude",
            "agent_status": "idle", "state_change_seq": 1, "state_labels": [],
            "tokens": [], "focused": true
        }))
        .unwrap(),
        serde_json::from_value(serde_json::json!({
            "pane_id": "w1:p2", "workspace_id": "w1", "tab_id": "t1",
            "name": "beta", "display_agent": "Claude Code", "agent": "claude",
            "agent_status": "working", "state_change_seq": 2, "state_labels": [],
            "tokens": [], "focused": false
        }))
        .unwrap(),
    ];
    let (view, cx) = cx.add_window_view(move |window, cx| {
        let mut view = layout_tests::fixture_window(window, cx);
        view.live.snapshot = Some(Arc::new(snap));
        view.live.status = crate::state::ConnectionStatus::Connected;
        view.favorites = Arc::new(Sets::starred(&[(
            crate::endpoint::LOCAL,
            "boot-1",
            &["w0:p1"],
        )]));
        // Set matching boot_id on snapshot
        let mut modified = (**view.live.snapshot.as_ref().unwrap()).clone();
        modified.boot_id = "boot-1".into();
        view.live.snapshot = Some(Arc::new(modified));
        view
    });
    cx.update(|window, cx| layout_tests::full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("sidebar-favorites-heading").is_some());
    assert!(cx.debug_bounds("favorite-mark-agent-w0:p1").is_some());
    assert!(cx.debug_bounds("favorite-mark-agent-w1:p2").is_none());
    view.read_with(cx, |view, _| {
        let order: Vec<&str> = view.sidebar_agents().into_iter().map(|(_, p)| p).collect();
        assert_eq!(order, vec!["w0:p1", "w1:p2"]);
    });
}
