//! A task cancelled while its agent starts keeps no agent or worktree.
use super::*;

/// Spawns child 2 under a running root, cancelling it while the `herdr`
/// call starting with `prefix` is held; `during` sees the task first.
fn cancel_during(fixture: &Fixture, prefix: &str, during: impl FnOnce(&Task)) -> Result<Spawned> {
    fixture.root(limits(3, 12, 2));
    fixture.gated(
        prefix,
        || fixture.spawn("p1", role("code", "a")),
        || {
            during(&fixture.task(2));
            let mut store = fixture.store();
            assert!(
                store
                    .transition(
                        2,
                        &[TaskState::Starting],
                        TaskState::Cancelled,
                        crate::ledger::ReasonChange::Keep,
                        chrono::Utc::now(),
                    )
                    .unwrap()
            );
        },
    )
}

fn assert_superseded(fixture: &Fixture, result: Result<Spawned>) {
    let refused = result.unwrap_err();
    assert!(
        matches!(
            &refused,
            Error::LaunchFailed { id: 2, source, .. } if matches!(**source, Error::Superseded { id: 2 })
        ),
        "{refused:?}"
    );
    assert_eq!(state(fixture, 2), TaskState::Cancelled);
    assert!(
        fixture
            .calls()
            .contains(&"worktree remove --workspace w12 --force".to_owned())
    );
}

#[test]
fn a_task_cancelled_before_its_worktree_is_recorded_starts_no_agent() {
    let fixture = Fixture::new("");
    let result = cancel_during(&fixture, "worktree create", |task| {
        assert_eq!(task.pane, None);
    });
    assert_superseded(&fixture, result);
    let calls = fixture.calls();
    assert!(
        !calls
            .iter()
            .any(|call| call.starts_with("agent start") && call.contains("--pane p2 "))
    );
    assert!(!calls.contains(&"guard default task-2".to_owned()));
}

#[test]
fn a_task_cancelled_while_its_agent_starts_loses_its_worktree() {
    let fixture = Fixture::new("");
    // The worktree is recorded, and guarded, before the agent starts.
    let result = cancel_during(&fixture, "agent start", |task| {
        assert_eq!(task.pane.as_deref(), Some("p2"));
        assert_eq!(task.workspace.as_deref(), Some("w12"));
    });
    assert_superseded(&fixture, result);
    assert!(fixture.calls().contains(&"guard default task-2".to_owned()));
}

#[test]
fn a_task_the_watcher_adopted_while_its_agent_started_keeps_it() {
    let mut fixture = Fixture::new("");
    let name = "task-launch-adopted";
    profile::install_named(&mut fixture, name);
    fixture.root(limits(3, 12, 2));
    // The root's own hold; only the child's is looked at.
    crate::claude_swap::released(name);
    let spawned = fixture.gated(
        "agent start",
        || fixture.spawn("p1", role("code", "a")),
        || {
            // The watcher saw the agent up after the starting grace.
            let adopted = fixture.store().transition(
                2,
                &[TaskState::Starting],
                TaskState::Running,
                crate::ledger::ReasonChange::Keep,
                chrono::Utc::now(),
            );
            assert!(adopted.unwrap());
        },
    );
    let held = crate::claude_swap::busy().contains(&name.to_owned());
    crate::claude_swap::released(name);
    spawned.unwrap();
    assert_eq!(state(&fixture, 2), TaskState::Running);
    let calls = fixture.calls();
    assert!(
        !calls.iter().any(|call| call.starts_with("worktree remove")),
        "{calls:?}"
    );
    assert!(held, "the child's agent holds its profile");
}
