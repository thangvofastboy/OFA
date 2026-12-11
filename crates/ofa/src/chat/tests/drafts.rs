#![allow(clippy::unwrap_used)]

use super::*;
use crate::chat::drafts::{Drafts, Place};

const OTHER_CWD: &str = "/work/other";

fn session_named(home: &Path, cwd: &str, name: &str) {
    let folder = transcript::project_folder(home, cwd);
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join(format!("{name}.jsonl"));
    let line = json!({"type": "user", "message": {"content": "hi"}});
    std::fs::write(path, format!("{line}\n")).unwrap();
}

fn focus_pane(
    view: &Entity<HerdrWindow>,
    cx: &mut VisualTestContext,
    pane: &str,
    tab: &str,
    cwd: &str,
) {
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let mut snapshot = (**view.live.snapshot.as_ref().unwrap()).clone();
            snapshot.focused_tab_id = Some(tab.into());
            snapshot.focused_pane_id = Some(pane.into());
            snapshot.panes = vec![
                serde_json::from_value(json!({
                    "pane_id": "w0:p1", "workspace_id": "w0", "tab_id": "t0", "label": null,
                    "cwd": CWD, "foreground_cwd": null, "focused": pane == "w0:p1",
                    "right_click_passthrough": false
                }))
                .unwrap(),
                serde_json::from_value(json!({
                    "pane_id": "w0:p2", "workspace_id": "w0", "tab_id": "t1", "label": null,
                    "cwd": OTHER_CWD, "foreground_cwd": null, "focused": pane == "w0:p2",
                    "right_click_passthrough": false
                }))
                .unwrap(),
            ];
            snapshot.agents = vec![
                serde_json::from_value(json!({
                    "pane_id": "w0:p1", "workspace_id": "w0", "tab_id": "t0",
                    "name": "first", "display_agent": "Claude Code", "agent": "claude",
                    "agent_status": "idle", "state_change_seq": 0, "state_labels": [],
                    "tokens": [], "focused": pane == "w0:p1"
                }))
                .unwrap(),
                serde_json::from_value(json!({
                    "pane_id": "w0:p2", "workspace_id": "w0", "tab_id": "t1",
                    "name": "second", "display_agent": "Claude Code", "agent": "claude",
                    "agent_status": "idle", "state_change_seq": 0, "state_labels": [],
                    "tokens": [], "focused": pane == "w0:p2"
                }))
                .unwrap(),
            ];
            let _ = cwd;
            view.live.snapshot = Some(Arc::new(snapshot));
        })
    });
}

#[gpui::test]
fn drafts_swap_per_chat_and_new_sessions_start_empty(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session_named(home.path(), CWD, "s1");
    session_named(home.path(), OTHER_CWD, "s2");
    let (view, cx) = window(cx, home.path(), Interface::App, "idle");
    focus_pane(&view, cx, "w0:p1", "t0", CWD);
    tick(&view, cx);

    cx.simulate_input("fix the flaky test");
    tick(&view, cx);

    // Switching to another agent swaps the composer without leaking text.
    focus_pane(&view, cx, "w0:p2", "t1", OTHER_CWD);
    tick(&view, cx);
    view.read_with(cx, |view, cx| {
        assert_eq!(view.chats.composer.as_ref().unwrap().read(cx).text(), "");
        let marks = Drafts::current(cx);
        assert!(marks.contains(&Place {
            endpoint: view.endpoints[0].id.clone(),
            pane: "w0:p1".into(),
        }));
    });

    // Returning to pane 1 restores its draft.
    focus_pane(&view, cx, "w0:p1", "t0", CWD);
    tick(&view, cx);
    view.read_with(cx, |view, cx| {
        assert_eq!(
            view.chats.composer.as_ref().unwrap().read(cx).text(),
            "fix the flaky test"
        );
    });

    // A newer session in the same pane (like `/clear`) starts empty.
    std::fs::remove_file(transcript::project_folder(home.path(), CWD).join("s1.jsonl")).unwrap();
    session_named(home.path(), CWD, "s1_clear");
    tick(&view, cx);
    view.read_with(cx, |view, cx| {
        assert_eq!(view.chats.composer.as_ref().unwrap().read(cx).text(), "");
    });
}
