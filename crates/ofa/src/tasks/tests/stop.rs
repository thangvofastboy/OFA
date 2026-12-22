//! Stop keys reach only the task's own agent: its kind, in the terminal it
//! started in. A pane id is reused once its agent is gone; a terminal id is
//! not.
use super::watch::row;
use super::*;
use crate::tasks::report::runs_own_agent;
use std::os::unix::process::ExitStatusExt;
use std::process::ExitStatus;

/// What `herdr agent get` prints for a `kind` agent, in `terminal` when
/// given.
fn got(kind: &str, terminal: Option<&str>) -> herdr_client::Result<Vec<u8>> {
    let mut agent = serde_json::json!({"agent": kind, "pane_id": "p2"});
    if let Some(terminal) = terminal {
        agent["terminal_id"] = terminal.into();
    }
    Ok(serde_json::json!({"result": {"agent": agent}})
        .to_string()
        .into_bytes())
}

fn exit(stderr: &str) -> herdr_client::Result<Vec<u8>> {
    Err(herdr_client::Error::ScriptExit {
        status: ExitStatus::from_raw(1 << 8),
        stderr: stderr.into(),
    })
}

#[test]
fn only_its_own_kind_in_its_own_terminal_is_its_agent() {
    // `row` records terminal `term2` for task 2's Claude agent.
    let task = row(2, Some(1), TaskState::Running);
    assert!(runs_own_agent(&task, got("claude", Some("term2"))).unwrap());
    assert!(!runs_own_agent(&task, got("claude", Some("term9"))).unwrap());
    assert!(!runs_own_agent(&task, got("codex", Some("term2"))).unwrap());
    assert!(!runs_own_agent(&task, Ok(b"not json".to_vec())).unwrap());
    // Herdr's answer without a terminal id does not confirm the recorded one.
    assert!(!runs_own_agent(&task, got("claude", None)).unwrap());
    assert!(!runs_own_agent(&task, got("claude", Some(""))).unwrap());
    // A task recorded before terminals were: the kind alone decides.
    let old = Task {
        terminal: None,
        ..task
    };
    assert!(runs_own_agent(&old, got("claude", Some("term9"))).unwrap());
}

#[test]
fn no_agent_in_the_pane_is_not_a_failure_to_read_it() {
    let task = row(2, Some(1), TaskState::Running);
    let not_found = r#"{"error":{"code":"agent_not_found","message":"agent target p2 not found"},"id":"cli:agent:get"}"#;
    assert!(!runs_own_agent(&task, exit(not_found)).unwrap());
    // Anything else, Herdr's other refusals included, is a failure to read.
    for stderr in [
        "",
        "ssh: connect to host box: Connection refused",
        r#"{"error":{"code":"server_unavailable","message":"no server"}}"#,
    ] {
        let failed = runs_own_agent(&task, exit(stderr)).unwrap_err();
        assert!(
            matches!(failed, herdr_client::Error::ScriptExit { .. }),
            "{failed:?}"
        );
    }
    let timeout = Err(herdr_client::Error::ScriptTimeout);
    assert!(matches!(
        runs_own_agent(&task, timeout),
        Err(herdr_client::Error::ScriptTimeout)
    ));
}

#[test]
fn a_launch_records_the_terminal_its_agent_starts_in() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    assert_eq!(fixture.task(1).terminal.as_deref(), Some("term1"));
    assert_eq!(fixture.task(2).terminal.as_deref(), Some("term2"));
}

#[test]
fn a_pane_reused_by_the_same_kind_of_agent_gets_no_stop_keys() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "lead")).unwrap();
    fixture.spawn("p2", kind("claude", "helper")).unwrap();
    // Task 3's agent left and another Claude agent now runs in its pane.
    std::fs::write(fixture.home.join("term.p3"), "term_other").unwrap();
    fixture
        .report(
            "p2",
            ReportRequest {
                cancel_children: true,
                ..done("enough")
            },
        )
        .unwrap();
    assert_eq!(state(&fixture, 3), TaskState::Cancelled);
    let calls = fixture.calls();
    assert!(calls.iter().any(|call| call == "agent get p3"), "{calls:?}");
    assert!(
        !calls
            .iter()
            .any(|call| call.starts_with("agent send-keys p3")),
        "{calls:?}"
    );
}
