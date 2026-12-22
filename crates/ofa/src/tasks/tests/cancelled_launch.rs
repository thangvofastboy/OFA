//! A watcher launch cancelled at its deadline, or one that never ran: the
//! deadline comes before the starting grace, a task adopted meanwhile keeps
//! its worktree, and each end is noted once.
use super::*;
use crate::tasks::watch::{LAUNCH_DEADLINE, STARTING_GRACE, Watcher, launch, not_launched};
use crate::tasks::worker::EVERY;
use herdr_client::protocol::AgentStatus::Working;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime};

/// A root and its running task 2, with task 3 claimed by a pass and
/// `starting`; its worktree will be `w13`.
fn claimed() -> Fixture {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "design")).unwrap();
    let mut queued = kind("claude", "build");
    queued.after = Some(2);
    fixture.spawn("p1", queued).unwrap();
    fixture.report("p2", done("designed")).unwrap();
    let started = fixture
        .with(|env| {
            Watcher::default().tick(
                env,
                &mut fixture.store(),
                &agents(&[("p1", Working)]),
                (Instant::now(), SystemTime::now()),
                Duration::MAX,
                true,
            )
        })
        .unwrap();
    assert_eq!(started, Some(3));
    fixture
}

/// Launches task 3, running `during` while its agent starts and then
/// cancelling the launch, as a pass past the deadline does.
fn cancelled_while_starting(fixture: &Fixture, during: impl FnOnce()) {
    let cancel = AtomicBool::new(false);
    fixture.gated(
        "agent start",
        || fixture.with_cancel(&cancel, |env| launch(env, &mut fixture.store(), 3)),
        || {
            during();
            cancel.store(true, Ordering::Release);
        },
    );
}

fn ends(fixture: &Fixture, id: i64) -> usize {
    fixture
        .timeline(id)
        .iter()
        .filter(|kind| **kind == TimelineKind::TaskEnded)
        .count()
}

#[test]
fn the_deadline_cancels_a_launch_before_the_grace_judges_it() {
    // A pass sets the cancel flag up to `EVERY` after the deadline; the
    // cancelled call then needs time to give up and clean up.
    let cancel_latency = Duration::from_secs(10);
    assert!(LAUNCH_DEADLINE + EVERY + cancel_latency < STARTING_GRACE);
}

#[test]
fn a_cancelled_launch_whose_task_was_adopted_keeps_its_worktree() {
    let fixture = claimed();
    cancelled_while_starting(&fixture, || {
        let adopted = fixture.store().transition(
            3,
            &[TaskState::Starting],
            TaskState::Running,
            crate::ledger::ReasonChange::Keep,
            chrono::Utc::now(),
        );
        assert!(adopted.unwrap());
    });
    assert_eq!(state(&fixture, 3), TaskState::Running);
    // The cancel stopped the launch at the agent start, before its prompt.
    assert!(
        !fixture
            .calls()
            .iter()
            .any(|call| call.starts_with("agent prompt p3")),
        "{:?}",
        fixture.calls()
    );
    assert!(
        !fixture
            .calls()
            .contains(&"worktree remove --workspace w13 --force".to_owned()),
        "{:?}",
        fixture.calls()
    );
    assert_eq!(ends(&fixture, 3), 0);
}

#[test]
fn a_launch_cancelled_after_it_was_lost_is_noted_once() {
    let fixture = claimed();
    cancelled_while_starting(&fixture, || {
        let mut watcher = Watcher::default();
        let observed = agents(&[("p1", Working)]);
        let t0 = Instant::now();
        fixture.tick(&mut watcher, &observed, t0);
        fixture.tick(&mut watcher, &observed, t0 + STARTING_GRACE);
        assert_eq!(state(&fixture, 3), TaskState::Failed);
    });
    assert!(
        !fixture
            .calls()
            .iter()
            .any(|call| call.starts_with("agent prompt p3")),
        "{:?}",
        fixture.calls()
    );
    assert_eq!(
        fixture.task(3).reason,
        Some(crate::ledger::Reason::LaunchLost)
    );
    assert_eq!(ends(&fixture, 3), 1);
    assert!(
        fixture
            .calls()
            .contains(&"worktree remove --workspace w13 --force".to_owned())
    );
}

#[test]
fn a_launch_with_no_thread_fails_its_task_at_once() {
    let fixture = claimed();
    not_launched(
        &mut fixture.store(),
        3,
        Error::LaunchThread(std::io::Error::other("no threads")),
    );
    assert_eq!(state(&fixture, 3), TaskState::Failed);
    assert_eq!(ends(&fixture, 3), 1);
    // A task no longer starting is left alone.
    not_launched(
        &mut fixture.store(),
        3,
        Error::LaunchThread(std::io::Error::other("no threads")),
    );
    assert_eq!(ends(&fixture, 3), 1);
}
