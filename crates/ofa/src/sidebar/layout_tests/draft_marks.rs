use super::*;
use crate::chat::drafts::{Drafts, Place};

#[gpui::test]
fn drafted_agent_row_shows_pencil_mark(cx: &mut gpui::TestAppContext) {
    let mut snap = snapshot(2);
    snap.agents = vec![
        serde_json::from_value(serde_json::json!({
            "pane_id": "w0:p1", "workspace_id": "w0", "tab_id": "t0",
            "name": "first", "display_agent": "Claude Code", "agent": "claude",
            "agent_status": "idle", "state_change_seq": 0, "state_labels": [],
            "tokens": [], "focused": true
        }))
        .unwrap(),
        serde_json::from_value(serde_json::json!({
            "pane_id": "w1:p2", "workspace_id": "w1", "tab_id": "t1",
            "name": "second", "display_agent": "Claude Code", "agent": "claude",
            "agent_status": "idle", "state_change_seq": 0, "state_labels": [],
            "tokens": [], "focused": false
        }))
        .unwrap(),
    ];
    cx.update(|cx| {
        let drafts = Drafts::default();
        drafts.install(cx);
        Drafts::record(
            cx,
            &Place {
                endpoint: crate::endpoint::LOCAL.into(),
                pane: "w0:p1".into(),
            },
            "s1",
            "keep this draft",
            None,
        );
    });
    let (view, cx) = cx.add_window_view(move |window, cx| {
        let mut view = fixture_window(window, cx);
        view.live.snapshot = Some(Arc::new(snap));
        view.live.status = crate::state::ConnectionStatus::Connected;
        view
    });
    let _ = view;
    cx.update(|window, cx| full_draw(window, cx).clear(cx));
    assert!(cx.debug_bounds("draft-mark-agent-w0:p1").is_some());
    assert!(cx.debug_bounds("draft-mark-agent-w1:p2").is_none());
}
