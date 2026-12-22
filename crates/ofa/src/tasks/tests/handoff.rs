//! A pass only claims a queued task's start; its launch runs apart, one at a
//! time, so a pass never waits on a worktree or an agent starting.
use super::*;
use crate::tasks::watch::{Watcher, launch};
use herdr_client::protocol::AgentStatus::Working;
use std::time::{Duration, SystemTime};

/// A root whose task 2 reported done, with task 3 queued after it; its
/// prompt is `prompt`.
fn ready(fail: &str, prompt: &str) -> Fixture {
    let fixture = Fixture::new(fail);
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "design")).unwrap();
    let mut queued = kind("claude", prompt);
    queued.after = Some(2);
    fixture.spawn("p1", queued).unwrap();
    fixture.report("p2", done("designed")).unwrap();
    fixture
}

/// One pass of a new watcher; `may_launch` says no launch is in flight.
fn pass(fixture: &Fixture, may_launch: bool) -> Option<i64> {
    fixture
        .with(|env| {
            Watcher::default().tick(
                env,
                &mut fixture.store(),
                &agents(&[("p1", Working)]),
                (Instant::now(), SystemTime::now()),
                Duration::MAX,
                may_launch,
            )
        })
        .unwrap()
}

#[test]
fn a_pass_claims_a_start_and_leaves_its_launch_to_the_caller() {
    let fixture = ready("", "build");
    assert_eq!(pass(&fixture, true), Some(3));
    assert_eq!(state(&fixture, 3), TaskState::Starting);
    assert_eq!(creates(&fixture.calls()).len(), 2, "root and task 2 only");
    fixture.with(|env| launch(env, &mut fixture.store(), 3));
    assert_eq!(state(&fixture, 3), TaskState::Running);
    assert_eq!(creates(&fixture.calls()).len(), 3);
}

#[test]
fn a_pass_with_a_launch_in_flight_starts_nothing() {
    let fixture = ready("", "build");
    assert_eq!(pass(&fixture, false), None);
    assert_eq!(state(&fixture, 3), TaskState::Queued);
    // A launch handed a task that is no longer starting does nothing.
    fixture.with(|env| launch(env, &mut fixture.store(), 3));
    assert_eq!(state(&fixture, 3), TaskState::Queued);
    assert_eq!(creates(&fixture.calls()).len(), 2);
}

#[test]
fn a_launch_that_fails_fails_its_task_and_says_so() {
    let fixture = ready("zzbreakzz", "zzbreakzz");
    assert_eq!(pass(&fixture, true), Some(3));
    fixture.with(|env| launch(env, &mut fixture.store(), 3));
    assert_eq!(state(&fixture, 3), TaskState::Failed);
    assert!(fixture.timeline(3).contains(&TimelineKind::TaskEnded));
}

#[test]
fn a_launch_lost_meanwhile_leaves_the_ending_to_who_lost_it() {
    let fixture = ready("", "build");
    assert_eq!(pass(&fixture, true), Some(3));
    fixture.gated(
        "agent start",
        || fixture.with(|env| launch(env, &mut fixture.store(), 3)),
        || {
            // A pass took the launch for lost; it notes the end itself.
            let lost = fixture.store().transition(
                3,
                &[TaskState::Starting],
                TaskState::Failed,
                crate::ledger::ReasonChange::Set(crate::ledger::Reason::LaunchLost),
                chrono::Utc::now(),
            );
            assert!(lost.unwrap());
        },
    );
    assert_eq!(state(&fixture, 3), TaskState::Failed);
    assert!(!fixture.timeline(3).contains(&TimelineKind::TaskEnded));
}
