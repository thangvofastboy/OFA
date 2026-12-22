use super::*;

#[test]
fn a_child_whose_agent_does_not_start_fails_and_loses_its_worktree() {
    let fixture = Fixture::new("--kind codex");
    fixture.root(limits(3, 12, 2));
    let failed = fixture.spawn("p1", role("design", "a")).unwrap_err();
    assert!(
        matches!(&failed, Error::LaunchFailed { id: 2, source, .. } if matches!(**source, Error::Orchestrator(_))),
        "{failed:?}"
    );
    let calls = fixture.calls();
    assert!(calls.contains(&"worktree remove --workspace w12 --force".to_owned()));
    let child = fixture.task(2);
    assert_eq!(child.state, TaskState::Failed);
    // The worktree was recorded before the agent start failed.
    assert_eq!(child.workspace.as_deref(), Some("w12"));
    // The slot is free again.
    assert_eq!(
        fixture.spawn("p1", role("code", "b")).unwrap().state,
        TaskState::Running
    );
}

#[test]
fn a_launch_failing_before_the_worktree_removes_nothing() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    // A parent with no branch cannot be a base.
    rusqlite::Connection::open(&fixture.ledger)
        .unwrap()
        .execute("UPDATE tasks SET branch = NULL WHERE id = 1", [])
        .unwrap();
    let failed = fixture.spawn("p1", role("code", "a")).unwrap_err();
    assert!(
        matches!(&failed, Error::LaunchFailed { id: 2, source, .. } if matches!(**source, Error::NotLaunched { id: 1 })),
        "{failed:?}"
    );
    assert_eq!(state(&fixture, 2), TaskState::Failed);
    assert!(
        !fixture
            .calls()
            .iter()
            .any(|call| call.starts_with("worktree remove"))
    );
}

#[test]
fn a_supervisor_whose_agent_does_not_start_fails_and_loses_its_worktree() {
    let fixture = Fixture::new("agent prompt");
    let failed = fixture
        .with(|env| start(env, &fixture.start_request(limits(3, 12, 2))))
        .unwrap_err();
    assert!(
        matches!(failed, Error::LaunchFailed { id: 1, .. }),
        "{failed:?}"
    );
    assert!(
        fixture
            .calls()
            .contains(&"worktree remove --workspace w11 --force".to_owned())
    );
    assert_eq!(state(&fixture, 1), TaskState::Failed);
}
