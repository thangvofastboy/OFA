#![allow(clippy::unwrap_used)]
// Not a glob: the parent's `gpui::*` would shadow the `#[test]` that
// `gpui::test` expands to.
use super::{Row, transcript};
use crate::{HerdrWindow, config::Interface, state::ConnectionStatus};
use gpui::{Entity, TestAppContext, VisualTestContext};
use serde_json::json;
use std::{path::Path, sync::Arc, time::Duration};

const CWD: &str = "/work/app";

/// A window connected to a daemon whose focused tab runs Claude Code in
/// `w0:p1`, with `status`, sessions looked for under `home`.
fn window<'a>(
    cx: &'a mut TestAppContext,
    home: &Path,
    view: Interface,
    status: &str,
) -> (Entity<HerdrWindow>, &'a mut VisualTestContext) {
    let home = home.to_owned();
    let status = status.to_owned();
    cx.add_window_view(move |window, cx| {
        let mut view_state = crate::sidebar::layout_tests::fixture_window(window, cx);
        let mut shown = serde_json::to_value(crate::sidebar::layout_tests::snapshot(1)).unwrap();
        shown["focused_workspace_id"] = "w0".into();
        shown["focused_tab_id"] = "t0".into();
        shown["focused_pane_id"] = "w0:p1".into();
        shown["panes"] = json!([{
            "pane_id": "w0:p1", "workspace_id": "w0", "tab_id": "t0", "label": null,
            "cwd": CWD, "foreground_cwd": null, "focused": true,
            "right_click_passthrough": false
        }]);
        shown["agents"] = json!([{
            "pane_id": "w0:p1", "workspace_id": "w0", "tab_id": "t0",
            "name": "fix the build", "display_agent": "Claude Code", "agent": "claude",
            "agent_status": status, "state_change_seq": 0, "state_labels": [],
            "tokens": [], "focused": true
        }]);
        view_state.live.snapshot = Some(Arc::new(serde_json::from_value(shown).unwrap()));
        view_state.live.status = ConnectionStatus::Connected;
        view_state.config.interface = view;
        view_state.chats.home = Some(home);
        view_state
    })
}

fn session(home: &Path, lines: &[serde_json::Value]) -> std::path::PathBuf {
    let folder = transcript::project_folder(home, CWD);
    std::fs::create_dir_all(&folder).unwrap();
    let path = folder.join("s.jsonl");
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    std::fs::write(&path, text).unwrap();
    path
}

/// A few window ticks, each as if the read and locate intervals had passed:
/// they count real time, which a test does not wait out.
fn tick(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    for _ in 0..3 {
        cx.update(|_, cx| {
            view.update(cx, |view, _| {
                for chat in view.chats.chats.values_mut() {
                    chat.read_at = None;
                    chat.located_at = None;
                }
            })
        });
        cx.update(|window, cx| view.update(cx, |view, cx| view.poll_chats(window, cx)));
        cx.run_until_parked();
        cx.executor().advance_clock(Duration::from_secs(4));
    }
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
}

fn rows(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Vec<String> {
    view.read_with(cx, |view, _| {
        let target = view.chats.shown.as_ref().unwrap();
        view.chats.chats[&target.key]
            .rows
            .iter()
            .map(|row| match row {
                Row::User(text) => format!("user: {text}"),
                Row::Sending(text) => format!("sending: {text}"),
                Row::Assistant(lines) => format!("agent: {}", lines.len()),
                Row::Tool { name, .. } => format!("tool: {name}"),
                Row::Note(text) => format!("note: {text}"),
            })
            .collect()
    })
}

#[gpui::test]
fn chat_view_shows_the_agents_session_in_place_of_its_terminal(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let path = session(
        home.path(),
        &[
            json!({"type": "user", "message": {"content": "fix it"}}),
            json!({"type": "assistant", "message": {"id": "m", "content": [
                {"type": "text", "text": "**Done**"},
                {"type": "tool_use", "id": "t", "name": "Bash", "input": {"command": "cargo test"}}]}}),
        ],
    );
    let (view, cx) = window(cx, home.path(), Interface::App, "idle");
    tick(&view, cx);
    assert!(cx.debug_bounds("chat").is_some());
    assert_eq!(rows(&view, cx), ["user: fix it", "agent: 1", "tool: Bash"]);
    // What the agent writes next shows on the next read.
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str(&format!(
        "{}\n",
        json!({"type": "user", "message": {"content": "thanks"}})
    ));
    std::fs::write(&path, text).unwrap();
    tick(&view, cx);
    assert_eq!(rows(&view, cx).last().unwrap(), "user: thanks");
}

#[gpui::test]
fn leaving_the_chat_view_gives_the_keyboard_back_to_the_terminal(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session(
        home.path(),
        &[json!({"type": "user", "message": {"content": "x"}})],
    );
    let (view, cx) = window(cx, home.path(), Interface::App, "idle");
    tick(&view, cx);
    let focused = |view: &Entity<HerdrWindow>, cx: &mut VisualTestContext| {
        cx.update(|window, cx| {
            let view = view.read(cx);
            let composer = view.chats.composer.as_ref().unwrap().read(cx).focus.clone();
            (composer.is_focused(window), view.focus.is_focused(window))
        })
    };
    assert_eq!(
        focused(&view, cx),
        (true, false),
        "the composer takes the keyboard"
    );
    cx.update(|_, cx| view.update(cx, |view, _| view.config.interface = Interface::Terminal));
    tick(&view, cx);
    assert_eq!(focused(&view, cx), (false, true));
}

#[gpui::test]
fn the_terminal_view_draws_no_chat(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session(
        home.path(),
        &[json!({"type": "user", "message": {"content": "x"}})],
    );
    let (view, cx) = window(cx, home.path(), Interface::Terminal, "idle");
    tick(&view, cx);
    assert!(cx.debug_bounds("chat").is_none());
    view.read_with(cx, |view, _| assert!(view.chats.shown.is_none()));
}

#[gpui::test]
fn an_agent_with_no_session_keeps_its_terminal(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let (view, cx) = window(cx, home.path(), Interface::App, "idle");
    tick(&view, cx);
    assert!(cx.debug_bounds("chat").is_none());
    view.read_with(cx, |view, _| assert!(view.shown_chat().is_none()));
}

#[gpui::test]
fn the_terminal_button_switches_back_and_the_chat_button_returns(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session(
        home.path(),
        &[json!({"type": "user", "message": {"content": "x"}})],
    );
    let (view, cx) = window(cx, home.path(), Interface::App, "idle");
    tick(&view, cx);
    cx.update(|window, cx| view.update(cx, |view, cx| view.show_chat_terminal(window, cx)));
    tick(&view, cx);
    assert!(cx.debug_bounds("chat").is_none());
    assert!(cx.debug_bounds("chat-return").is_some());
    view.read_with(cx, |view, _| assert!(view.chat_left().is_some()));
    let key = view.read_with(cx, |view, _| view.chat_left().unwrap());
    cx.update(|_, cx| view.update(cx, |view, _| view.chats.wants_chat.insert(key, true)));
    tick(&view, cx);
    assert!(cx.debug_bounds("chat").is_some());
}

#[gpui::test]
fn a_waiting_agent_is_answered_in_its_terminal(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session(
        home.path(),
        &[json!({"type": "user", "message": {"content": "x"}})],
    );
    let (view, cx) = window(cx, home.path(), Interface::App, "blocked");
    tick(&view, cx);
    assert!(cx.debug_bounds("chat-blocked").is_some());
    assert!(
        cx.debug_bounds("chat-send").is_none(),
        "nothing is typed over its question"
    );
    cx.update(|window, cx| view.update(cx, |view, cx| view.answer_in_terminal(window, cx)));
    tick(&view, cx);
    assert!(cx.debug_bounds("chat").is_none());
    // Once the agent moves on, the chat comes back by itself.
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            let mut snapshot = (**view.live.snapshot.as_ref().unwrap()).clone();
            snapshot.agents[0].agent_status = herdr_client::protocol::AgentStatus::Working;
            view.live.snapshot = Some(Arc::new(snapshot));
        })
    });
    tick(&view, cx);
    assert!(cx.debug_bounds("chat").is_some());
}

#[gpui::test]
fn sending_needs_a_connection_and_keeps_the_text_otherwise(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session(
        home.path(),
        &[json!({"type": "user", "message": {"content": "x"}})],
    );
    let (view, cx) = window(cx, home.path(), Interface::App, "idle");
    tick(&view, cx);
    cx.simulate_input("run the tests");
    cx.simulate_keystrokes("enter");
    view.read_with(cx, |view, cx| {
        // The fixture has no daemon to type into: the text stays in the box.
        let composer = view.chats.composer.as_ref().unwrap();
        assert_eq!(composer.read(cx).text(), "run the tests");
        let (flash, _) = view.flash.as_ref().unwrap();
        assert_eq!(flash.text.as_ref(), crate::Error::NotConnected.to_string());
    });
}

mod composer;
mod diff;
mod drafts;
mod interface_ide;
mod question;
mod return_button;
