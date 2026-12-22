//! What the watcher leaves behind when it ends a task: a timeline entry, a
//! reason where one says more than the state, and a parent kept waiting by
//! its sub-tasks however many there are.
use super::*;
use crate::ledger::{NewTask, Reason, ReasonChange};
use crate::tasks::watch::{RUNNING_GRACE, STARTING_GRACE, Watcher};
use chrono::Utc;
use herdr_client::protocol::AgentStatus::{Idle, Working};

fn ended(fixture: &Fixture, id: i64) -> bool {
    fixture.timeline(id).contains(&TimelineKind::TaskEnded)
}

#[test]
fn an_unreported_task_and_a_cancelled_dependent_are_in_the_timeline() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "design")).unwrap();
    let mut queued = kind("claude", "build");
    queued.after = Some(2);
    fixture.spawn("p1", queued).unwrap();
    let mut watcher = Watcher::default();
    let t0 = Instant::now();
    let idle = agents(&[("p1", Working), ("p2", Idle)]);
    fixture.tick(&mut watcher, &idle, t0);
    fixture.tick(&mut watcher, &idle, t0 + RUNNING_GRACE);
    let unreported = fixture.task(2);
    assert_eq!(unreported.state, TaskState::FinishedUnreported);
    assert_eq!(unreported.reason, None, "the state says it");
    assert!(ended(&fixture, 2));
    fixture.tick(&mut watcher, &idle, t0 + RUNNING_GRACE);
    let dependent = fixture.task(3);
    assert_eq!(dependent.state, TaskState::Cancelled);
    assert_eq!(dependent.reason, Some(Reason::DependencyFailed));
    assert!(ended(&fixture, 3));
}

#[test]
fn a_lost_launch_says_so() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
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
    let mut watcher = Watcher::default();
    let t0 = Instant::now();
    let observed = agents(&[("p1", Working)]);
    fixture.tick(&mut watcher, &observed, t0);
    fixture.tick(&mut watcher, &observed, t0 + STARTING_GRACE);
    let failed = fixture.task(lost.id);
    assert_eq!(failed.state, TaskState::Failed);
    assert_eq!(failed.reason, Some(Reason::LaunchLost));
    assert!(ended(&fixture, lost.id));
}

#[test]
fn an_orphan_says_its_parent_ended() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "a")).unwrap();
    let ended_root = fixture
        .store()
        .transition(
            1,
            &[TaskState::Running],
            TaskState::Failed,
            ReasonChange::Keep,
            Utc::now(),
        )
        .unwrap();
    assert!(ended_root);
    fixture.tick(
        &mut Watcher::default(),
        &agents(&[("p2", Working)]),
        Instant::now(),
    );
    let orphan = fixture.task(2);
    assert_eq!(orphan.state, TaskState::Cancelled);
    assert_eq!(orphan.reason, Some(Reason::ParentEnded));
    assert!(ended(&fixture, 2));
}

#[test]
fn a_parent_waits_on_any_open_child_or_owed_notice() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "a")).unwrap();
    let mut store = fixture.store();
    assert!(store.waiting_on_children(1).unwrap(), "an open child");
    assert!(!store.waiting_on_children(2).unwrap(), "no child at all");
    fixture.report("p2", done("a")).unwrap();
    assert!(store.waiting_on_children(1).unwrap(), "its notice owed");
    assert!(store.mark_notice_delivered(2).unwrap());
    assert!(!store.waiting_on_children(1).unwrap(), "told");
}
