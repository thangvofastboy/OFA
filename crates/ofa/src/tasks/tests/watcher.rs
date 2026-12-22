//! The watcher's passes against a real ledger and the fake `herdr`.
use super::*;
use crate::ledger::{NewTask, Reason, ReasonChange};
use crate::tasks::watch::{RUNNING_GRACE, STARTING_GRACE, Watcher};
use chrono::Utc;
use herdr_client::protocol::AgentStatus::{Idle, Working};

fn failed(text: &str) -> ReportRequest {
    ReportRequest {
        status: ReportStatus::Failed,
        ..done(text)
    }
}

#[test]
fn a_done_dependency_starts_queued_tasks_oldest_first_within_the_running_limit() {
    let fixture = Fixture::new("");
    fixture.root(limits(1, 12, 2));
    fixture.spawn("p1", kind("claude", "design")).unwrap();
    let mut queued = kind("claude", "build");
    queued.after = Some(2);
    assert_eq!(
        fixture.spawn("p1", queued.clone()).unwrap().state,
        TaskState::Queued
    );
    assert_eq!(
        fixture.spawn("p1", queued).unwrap().state,
        TaskState::Queued
    );
    let mut watcher = Watcher::default();
    let now = Instant::now();
    let busy = agents(&[("p1", Working), ("p2", Working)]);
    fixture.tick(&mut watcher, &busy, now);
    assert_eq!(
        state(&fixture, 3),
        TaskState::Queued,
        "task 2 has not reported"
    );
    fixture.report("p2", done("designed")).unwrap();
    fixture.tick(&mut watcher, &agents(&[("p1", Working)]), now);
    // One running slot: the oldest queued task takes it, the other waits.
    assert_eq!(state(&fixture, 3), TaskState::Running);
    assert_eq!(fixture.task(3).pane.as_deref(), Some("p3"));
    assert_eq!(state(&fixture, 4), TaskState::Queued);
    fixture.tick(
        &mut watcher,
        &agents(&[("p1", Working), ("p3", Working)]),
        now,
    );
    assert_eq!(
        state(&fixture, 4),
        TaskState::Queued,
        "the slot is still taken"
    );
    fixture.report("p3", done("built")).unwrap();
    fixture.tick(&mut watcher, &agents(&[("p1", Working)]), now);
    assert_eq!(state(&fixture, 4), TaskState::Running);
    let starts = creates(&fixture.calls()).len();
    assert_eq!(starts, 4, "root, task 2, task 3 and task 4");
}

#[test]
fn a_failed_dependency_cancels_the_queued_task() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "design")).unwrap();
    let mut queued = kind("claude", "build");
    queued.after = Some(2);
    fixture.spawn("p1", queued).unwrap();
    fixture.report("p2", failed("no design")).unwrap();
    fixture.tick(
        &mut Watcher::default(),
        &agents(&[("p1", Working)]),
        Instant::now(),
    );
    let cancelled = fixture.task(3);
    assert_eq!(cancelled.state, TaskState::Cancelled);
    assert_eq!(cancelled.reason, Some(Reason::DependencyFailed));
    assert_eq!(creates(&fixture.calls()).len(), 2, "task 3 never started");
}

#[test]
fn a_root_that_ended_has_its_waiting_children_cancelled_and_nobody_told() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "design")).unwrap();
    let mut queued = kind("claude", "build");
    queued.after = Some(2);
    fixture.spawn("p1", queued).unwrap();
    let waiting = fixture.spawn("p1", kind("gemini", "review")).unwrap();
    assert_eq!(waiting.state, TaskState::AwaitingApproval);
    // The root ends some other way than its report, its tree left open.
    let ended = fixture
        .store()
        .transition(
            1,
            &[TaskState::Running],
            TaskState::Failed,
            ReasonChange::Keep,
            Utc::now(),
        )
        .unwrap();
    assert!(ended);
    let mut watcher = Watcher::default();
    let now = Instant::now();
    let observed = agents(&[("p2", Working)]);
    fixture.tick(&mut watcher, &observed, now);
    for id in [2, 3, 4] {
        assert_eq!(state(&fixture, id), TaskState::Cancelled, "task {id}");
    }
    // The running one's agent is stopped.
    let calls = fixture.calls();
    assert!(
        calls.iter().any(|call| call == "agent send-keys p2 ctrl+c"),
        "{calls:?}"
    );
    fixture.tick(&mut watcher, &observed, now);
    for id in [2, 3, 4] {
        assert!(fixture.task(id).notice_delivered, "task {id}");
    }
    assert_eq!(fixture.notices(), Vec::<String>::new());
    assert!(
        !fixture.store().tasks_to_watch().unwrap(),
        "the tree is finished"
    );
}

#[test]
fn a_launch_that_never_got_an_agent_fails_and_frees_its_slot() {
    let fixture = Fixture::new("");
    fixture.root(limits(1, 12, 2));
    // A spawn whose app died before the launch: `Starting`, no pane.
    let task = NewTask {
        repo: fixture.repo.to_string_lossy().into_owned(),
        title: "lost".into(),
        prompt: "lost".into(),
        role: None,
        kind: "claude".into(),
        model: None,
        effort: None,
        profile: None,
        retry_of: None,
    };
    let lost = fixture
        .store()
        .insert_child(1, &task, None, Utc::now())
        .unwrap();
    assert_eq!(lost.state, TaskState::Starting);
    let next = fixture.spawn("p1", kind("claude", "next")).unwrap();
    assert_eq!(next.state, TaskState::AwaitingApproval, "the slot is taken");
    let mut watcher = Watcher::default();
    let t0 = Instant::now();
    let observed = agents(&[("p1", Working)]);
    fixture.tick(&mut watcher, &observed, t0);
    assert_eq!(state(&fixture, lost.id), TaskState::Starting);
    fixture.tick(&mut watcher, &observed, t0 + STARTING_GRACE);
    assert_eq!(state(&fixture, lost.id), TaskState::Failed);
    let after = fixture.spawn("p1", kind("claude", "again")).unwrap();
    assert_eq!(after.state, TaskState::Running, "the slot is free again");
}

#[test]
fn an_agent_that_stopped_without_reporting_ends_its_task_and_subtree() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "lead")).unwrap();
    fixture.spawn("p2", kind("claude", "helper")).unwrap();
    let mut watcher = Watcher::default();
    let t0 = Instant::now();
    // Task 2's agent is gone from its pane; its own child still works.
    let observed = agents(&[("p1", Working), ("p3", Working)]);
    fixture.tick(&mut watcher, &observed, t0);
    assert_eq!(state(&fixture, 2), TaskState::Running);
    fixture.tick(&mut watcher, &observed, t0 + RUNNING_GRACE);
    assert_eq!(state(&fixture, 2), TaskState::FinishedUnreported);
    assert_eq!(state(&fixture, 3), TaskState::Cancelled);
    let calls = fixture.calls();
    assert!(
        calls.iter().any(|call| call == "agent send-keys p3 ctrl+c"),
        "{calls:?}"
    );
    assert!(
        !calls
            .iter()
            .any(|call| call.starts_with("agent send-keys p2")),
        "the task that stopped keeps its pane as it is"
    );
}

#[test]
fn a_report_that_lands_first_wins_over_the_grace() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "lead")).unwrap();
    let mut watcher = Watcher::default();
    let t0 = Instant::now();
    let observed = agents(&[("p1", Working), ("p2", Idle)]);
    fixture.tick(&mut watcher, &observed, t0);
    fixture.report("p2", done("done late")).unwrap();
    fixture.tick(&mut watcher, &observed, t0 + RUNNING_GRACE);
    assert_eq!(state(&fixture, 2), TaskState::Done);
}
