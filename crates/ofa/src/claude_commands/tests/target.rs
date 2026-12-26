//! `claude_target`: the pane must hold a Claude agent that can take the text.
use super::*;
use herdr_client::protocol::{AgentStatus, ClientShellSnapshot};

/// One agent in pane `p0`, of `kind`, in `status`.
fn snapshot(kind: &str, status: AgentStatus) -> ClientShellSnapshot {
    let mut snapshot = crate::sidebar::layout_tests::snapshot(1);
    snapshot.agents.truncate(1);
    snapshot.agents[0].agent = Some(kind.to_owned());
    snapshot.agents[0].agent_status = status;
    snapshot
}

#[test]
fn only_a_claude_pane_is_a_target() {
    let codex = snapshot("codex", AgentStatus::Idle);
    assert_eq!(claude_target(&codex, "p0", false), Err(Refusal::NotClaude));
    let claude = snapshot("claude", AgentStatus::Idle);
    assert_eq!(claude_target(&claude, "p9", false), Err(Refusal::NotClaude));
    let mut unnamed = claude.clone();
    unnamed.agents[0].agent = None;
    assert_eq!(
        claude_target(&unnamed, "p0", false),
        Err(Refusal::NotClaude)
    );
    assert_eq!(claude_target(&claude, "p0", true), Ok(()));
}

#[test]
fn a_blocked_agent_is_never_typed_into() {
    let blocked = snapshot("claude", AgentStatus::Blocked);
    for idle_only in [false, true] {
        assert_eq!(
            claude_target(&blocked, "p0", idle_only),
            Err(Refusal::AgentBlocked)
        );
    }
    // Not Claude is reported first.
    let other = snapshot("codex", AgentStatus::Blocked);
    assert_eq!(claude_target(&other, "p0", false), Err(Refusal::NotClaude));
}

#[test]
fn idle_only_waits_for_idle_or_done() {
    for status in [AgentStatus::Working, AgentStatus::Unknown] {
        let busy = snapshot("claude", status);
        assert_eq!(claude_target(&busy, "p0", true), Err(Refusal::AgentBusy));
        assert_eq!(claude_target(&busy, "p0", false), Ok(()));
    }
    for status in [AgentStatus::Idle, AgentStatus::Done] {
        assert_eq!(
            claude_target(&snapshot("claude", status), "p0", true),
            Ok(())
        );
    }
}

#[test]
fn refusals_have_stable_codes() {
    assert_eq!(Refusal::NotClaude.code(), "not_claude");
    assert_eq!(Refusal::AgentBlocked.code(), "agent_blocked");
    assert_eq!(Refusal::AgentBusy.code(), "agent_busy");
    let error: Error = Refusal::AgentBusy.into();
    assert!(matches!(error, Error::Refused(Refusal::AgentBusy)));
}
