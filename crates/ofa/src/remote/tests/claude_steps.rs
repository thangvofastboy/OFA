//! The window's half of a phone's Claude command, against a real window's
//! endpoints: each step finds the pane and checks it again before typing.
use crate::{
    claude_commands::{Danger, Refusal},
    endpoint::Endpoint,
    remote::{
        api::{ClaudeAnswer, ClaudeCall, ClaudeFailure, ClaudePane, Typed},
        desk::claude_step,
    },
    sidebar::layout_tests::{fixture_window, snapshot},
    window::HerdrWindow,
};
use herdr_client::{
    ConnectTarget,
    protocol::{AgentStatus, ClientShellPane, ClientShellSnapshot},
};
use std::{path::PathBuf, sync::Arc};

/// A snapshot of boot `boot` whose pane `p0` holds a `kind` agent in `status`.
fn listing(boot: &str, kind: &str, status: AgentStatus) -> Arc<ClientShellSnapshot> {
    let mut snapshot = snapshot(1);
    snapshot.boot_id = boot.to_owned();
    snapshot.agents.truncate(1);
    snapshot.agents[0].agent = Some(kind.to_owned());
    snapshot.agents[0].agent_status = status;
    snapshot.panes.push(ClientShellPane {
        pane_id: "p0".to_owned(),
        workspace_id: "w0".to_owned(),
        tab_id: "t0".to_owned(),
        label: None,
        cwd: None,
        foreground_cwd: None,
        focused: false,
        right_click_passthrough: false,
    });
    Arc::new(snapshot)
}

/// The selected host `a` and the host `b` both hold `p0`; `b`'s agent is
/// `kind` in `status`.
fn hosts(view: &mut HerdrWindow, kind: &str, status: AgentStatus) {
    let socket = ConnectTarget::Socket(PathBuf::from("/run/b/herdr-client.sock"));
    let mut b = Endpoint::new("b".to_owned(), "Box B".to_owned(), socket.clone(), true);
    b.live.snapshot = Some(listing("boot-b", kind, status));
    let a = Endpoint::new("a".to_owned(), "Here".to_owned(), socket, true);
    view.endpoints = vec![a, b];
    view.selected_endpoint = 0;
    view.live.snapshot = Some(listing("boot-a", "claude", AgentStatus::Idle));
}

fn run(
    cx: &mut gpui::TestAppContext,
    kind: &str,
    status: AgentStatus,
    call: ClaudeCall,
) -> Result<ClaudeAnswer, ClaudeFailure> {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            hosts(view, kind, status);
            claude_step(view, call)
        })
    })
}

fn pane(danger: Danger, host: Option<&str>) -> ClaudeCall {
    ClaudeCall::Pane {
        danger,
        host: host.map(str::to_owned),
        idle_only: false,
        pane: "p0".to_owned(),
    }
}

fn words(boot: &str, tab: &str) -> ClaudeCall {
    ClaudeCall::Words {
        boot_id: boot.to_owned(),
        host: "b".to_owned(),
        idle_only: false,
        pane: "p0".to_owned(),
        tab_id: tab.to_owned(),
        text: "/profile list".to_owned(),
    }
}

fn enter(boot: &str) -> ClaudeCall {
    ClaudeCall::Enter {
        idle_only: false,
        pane: "p0".to_owned(),
        typed: Typed {
            boot_id: boot.to_owned(),
            host_id: "b".to_owned(),
        },
    }
}

#[gpui::test]
fn a_preview_names_the_host_and_tab_of_a_claude_pane(cx: &mut gpui::TestAppContext) {
    let named = run(
        cx,
        "claude",
        AgentStatus::Working,
        pane(Danger::None, Some("b")),
    );
    let Ok(ClaudeAnswer::Pane(named)) = named else {
        panic!("{named:?}");
    };
    assert_eq!(
        named,
        ClaudePane {
            boot_id: "boot-b".to_owned(),
            host: "Box B".to_owned(),
            host_id: "b".to_owned(),
            tab: "tab 1".to_owned(),
            tab_id: "t0".to_owned(),
        }
    );
}

#[gpui::test]
fn a_plain_command_prefers_the_selected_host(cx: &mut gpui::TestAppContext) {
    let named = run(cx, "claude", AgentStatus::Idle, pane(Danger::None, None));
    assert!(matches!(named, Ok(ClaudeAnswer::Pane(ClaudePane { host_id, .. })) if host_id == "a"));
}

#[gpui::test]
fn a_command_to_confirm_never_guesses_between_hosts(cx: &mut gpui::TestAppContext) {
    let guessed = run(
        cx,
        "claude",
        AgentStatus::Idle,
        pane(Danger::Destructive, None),
    );
    assert!(matches!(guessed, Err(ClaudeFailure::App(_))), "{guessed:?}");
}

#[gpui::test]
fn a_pane_without_claude_is_refused_before_typing(cx: &mut gpui::TestAppContext) {
    let refused = run(cx, "codex", AgentStatus::Idle, words("boot-b", "t0"));
    assert!(
        matches!(refused, Err(ClaudeFailure::Refused(Refusal::NotClaude))),
        "{refused:?}"
    );
}

#[gpui::test]
fn words_wait_for_the_previewed_boot(cx: &mut gpui::TestAppContext) {
    // Herdr reuses `p0` after a restart; the restarted pane is not the one
    // the phone previewed.
    let restarted = run(cx, "claude", AgentStatus::Idle, words("boot-old", "t0"));
    assert!(
        matches!(restarted, Err(ClaudeFailure::Stale)),
        "{restarted:?}"
    );
}

#[gpui::test]
fn words_wait_for_the_previewed_tab(cx: &mut gpui::TestAppContext) {
    let moved = run(cx, "claude", AgentStatus::Idle, words("boot-b", "t1"));
    assert!(matches!(moved, Err(ClaudeFailure::Stale)), "{moved:?}");
}

#[gpui::test]
fn enter_waits_for_the_same_boot(cx: &mut gpui::TestAppContext) {
    let moved = run(cx, "claude", AgentStatus::Idle, enter("boot-old"));
    assert!(matches!(moved, Err(ClaudeFailure::Stale)), "{moved:?}");
}

#[gpui::test]
fn enter_is_not_sent_to_a_blocked_agent(cx: &mut gpui::TestAppContext) {
    let blocked = run(cx, "claude", AgentStatus::Blocked, enter("boot-b"));
    assert!(
        matches!(blocked, Err(ClaudeFailure::Refused(Refusal::AgentBlocked))),
        "{blocked:?}"
    );
}
