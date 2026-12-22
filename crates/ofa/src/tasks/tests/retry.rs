//! The user re-running a failed or cancelled task: a new task of the same
//! parent, with the same prompt and agent, waiting on its `after` task or
//! that task's newest re-run, placed against the tree's limits and pause
//! like any spawn.
use super::watch::row;
use super::*;
use crate::ledger::ReasonChange;
use crate::tasks::wake::line;
use chrono::Utc;

fn failed(text: &str) -> ReportRequest {
    ReportRequest {
        status: ReportStatus::Failed,
        ..done(text)
    }
}

fn rerun(fixture: &Fixture, id: i64) -> Result<Spawned> {
    fixture.with(|env| retry(env, id, None))
}

/// A root in `p1` whose sub-task 2 reported done and whose sub-task 3,
/// started after 2, reported failed.
fn after_done_then_failed() -> Fixture {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("design", "Design it")).unwrap();
    fixture.report("p2", done("designed")).unwrap();
    let mut code = role("code", "Build it");
    code.effort = Some("high".into());
    code.after = Some(2);
    fixture.spawn("p1", code).unwrap();
    fixture.report("p3", failed("tests fail")).unwrap();
    assert_eq!(state(&fixture, 3), TaskState::Failed);
    fixture
}

#[test]
fn a_failed_task_reruns_under_its_parent_with_its_prompt_agent_and_after() {
    let fixture = after_done_then_failed();

    let spawned = rerun(&fixture, 3).unwrap();

    assert_eq!(spawned.id, 4);
    assert_eq!(spawned.after, Some(2));
    assert_eq!(spawned.state, TaskState::Running);
    assert_eq!(spawned.pane.as_deref(), Some("p4"));
    let (old, new) = (fixture.task(3), fixture.task(4));
    assert_eq!(new.retry_of, Some(3));
    assert_eq!(new.parent_id, Some(1));
    assert_eq!(new.after_id, Some(2));
    assert_eq!(
        (
            &new.prompt,
            &new.title,
            &new.role,
            &new.kind,
            &new.model,
            &new.effort
        ),
        (
            &old.prompt,
            &old.title,
            &old.role,
            &old.kind,
            &old.model,
            &old.effort
        )
    );
    assert_eq!(fixture.timeline(4), [TimelineKind::TaskSpawned]);
    assert_eq!(fixture.store().retried(3).unwrap(), Some(4));
}

#[test]
fn a_task_is_rerun_once_but_its_rerun_may_be_rerun() {
    let fixture = after_done_then_failed();
    rerun(&fixture, 3).unwrap();
    let before = creates(&fixture.calls()).len();

    let twice = rerun(&fixture, 3).unwrap_err();
    assert!(
        matches!(twice, Error::AlreadyRetried { id: 3, by: 4 }),
        "{twice:?}"
    );
    assert_eq!(creates(&fixture.calls()).len(), before);

    fixture.report("p4", failed("still failing")).unwrap();
    let again = rerun(&fixture, 4).unwrap();
    assert_eq!(again.id, 5);
    assert_eq!(fixture.task(5).retry_of, Some(4));
}

#[test]
fn only_an_ended_sub_task_that_did_not_succeed_is_rerun() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "a")).unwrap();
    fixture.spawn("p1", kind("claude", "b")).unwrap();
    fixture.report("p3", done("b")).unwrap();

    let missing = rerun(&fixture, 99).unwrap_err();
    assert!(matches!(missing, Error::NotFound { id: 99 }), "{missing:?}");
    let running = rerun(&fixture, 2).unwrap_err();
    assert!(
        matches!(
            running,
            Error::NotRetriable {
                id: 2,
                state: TaskState::Running
            }
        ),
        "{running:?}"
    );
    let succeeded = rerun(&fixture, 3).unwrap_err();
    assert!(
        matches!(
            succeeded,
            Error::NotRetriable {
                id: 3,
                state: TaskState::Done
            }
        ),
        "{succeeded:?}"
    );

    // Ended without a report counts as failed.
    assert!(
        fixture
            .store()
            .transition(
                2,
                &[TaskState::Running],
                TaskState::FinishedUnreported,
                ReasonChange::Keep,
                Utc::now(),
            )
            .unwrap()
    );
    assert_eq!(rerun(&fixture, 2).unwrap().id, 4);

    // A root starts again from the start dialog, so policy runs again.
    fixture.with(|env| cancel(env, 1)).unwrap();
    let root = rerun(&fixture, 1).unwrap_err();
    assert!(matches!(root, Error::RootRetry { id: 1 }), "{root:?}");
    assert_eq!(fixture.store().tasks_of_root(1).unwrap().len(), 4);
}

#[test]
fn a_rerun_waits_on_the_newest_rerun_of_its_failed_after_task() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "a")).unwrap();
    for prompt in ["b", "c"] {
        let mut queued = kind("claude", prompt);
        queued.after = Some(2);
        fixture.spawn("p1", queued).unwrap();
    }
    fixture.with(|env| cancel(env, 3)).unwrap();
    fixture.with(|env| cancel(env, 4)).unwrap();
    fixture.report("p2", failed("a")).unwrap();

    let refused = rerun(&fixture, 3).unwrap_err();
    assert!(
        matches!(refused, Error::DependencyNotDone { id: 3, after: 2 }),
        "{refused:?}"
    );
    assert_eq!(refused.to_string(), "Re-run task 2 first");
    assert_eq!(fixture.store().tasks_of_root(1).unwrap().len(), 4);

    // Task 2's re-run fails too: the refusal names the end of the chain.
    let failing = rerun(&fixture, 2).unwrap();
    assert_eq!(failing.id, 5);
    fixture
        .report(failing.pane.as_deref().unwrap(), failed("a again"))
        .unwrap();
    let refused = rerun(&fixture, 3).unwrap_err();
    assert!(
        matches!(refused, Error::DependencyNotDone { id: 3, after: 5 }),
        "{refused:?}"
    );

    // While the chain's newest re-run is open, the re-run queues behind it.
    let open = rerun(&fixture, 5).unwrap();
    assert_eq!(open.id, 6);
    let queued = rerun(&fixture, 3).unwrap();
    assert_eq!(
        (queued.id, queued.after, queued.state, queued.pane),
        (7, Some(6), TaskState::Queued, None)
    );
    assert_eq!(fixture.task(7).retry_of, Some(3));

    // Once that re-run is done, a re-run behind it starts from it.
    fixture
        .report(open.pane.as_deref().unwrap(), done("a works"))
        .unwrap();
    let started = rerun(&fixture, 4).unwrap();
    assert_eq!(
        (started.after, started.state),
        (Some(6), TaskState::Running)
    );
}

#[test]
fn a_denied_rerun_does_not_count_and_stands_for_the_task_it_reran() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    // Gemini is outside the limits, so each run of task 2 waits for approval.
    fixture.spawn("p1", kind("gemini", "a")).unwrap();
    let first = fixture.with(|env| approve(env, 2, None)).unwrap();
    let mut behind = kind("claude", "b");
    behind.after = Some(2);
    fixture.spawn("p1", behind).unwrap();
    fixture.with(|env| cancel(env, 3)).unwrap();
    fixture
        .report(first.pane.as_deref().unwrap(), failed("a"))
        .unwrap();

    let waiting = rerun(&fixture, 2).unwrap();
    assert_eq!(
        (waiting.id, waiting.state),
        (4, TaskState::AwaitingApproval)
    );
    let twice = rerun(&fixture, 2).unwrap_err();
    assert!(
        matches!(twice, Error::AlreadyRetried { id: 2, by: 4 }),
        "{twice:?}"
    );
    let queued = rerun(&fixture, 3).unwrap();
    assert_eq!(
        (queued.id, queued.after, queued.state),
        (5, Some(4), TaskState::Queued)
    );
    fixture.with(|env| deny(env, 4)).unwrap();
    fixture.with(|env| cancel(env, 5)).unwrap();

    let denied = rerun(&fixture, 4).unwrap_err();
    assert!(
        matches!(
            denied,
            Error::NotRetriable {
                id: 4,
                state: TaskState::Denied
            }
        ),
        "{denied:?}"
    );
    // The denied re-run never ran, so task 2 is re-run again.
    let again = rerun(&fixture, 2).unwrap();
    assert_eq!(again.id, 6);
    assert_eq!(fixture.store().retried(2).unwrap(), Some(6));
    let approved = fixture.with(|env| approve(env, 6, None)).unwrap();
    fixture
        .report(approved.pane.as_deref().unwrap(), done("a works"))
        .unwrap();

    // Task 5 waited on the denied re-run; its re-run waits on task 2's newest.
    let rerun_of_five = rerun(&fixture, 5).unwrap();
    assert_eq!(
        (rerun_of_five.after, rerun_of_five.state),
        (Some(6), TaskState::Running)
    );
}

#[test]
fn a_task_whose_supervisor_ended_is_not_rerun() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "a")).unwrap();
    fixture.report("p2", failed("a")).unwrap();
    fixture.with(|env| cancel(env, 1)).unwrap();

    let refused = rerun(&fixture, 2).unwrap_err();
    assert!(
        matches!(refused, Error::ParentEnded { id: 2 }),
        "{refused:?}"
    );
    assert_eq!(fixture.store().tasks_of_root(1).unwrap().len(), 2);
}

#[test]
fn a_rerun_in_a_paused_tree_waits_for_the_resume() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "a")).unwrap();
    fixture.report("p2", failed("a")).unwrap();
    fixture.with(|env| pause(env, 1)).unwrap();
    let before = creates(&fixture.calls()).len();

    let spawned = rerun(&fixture, 2).unwrap();

    assert_eq!(spawned.state, TaskState::Queued);
    assert_eq!(spawned.reason, Some(crate::ledger::Reason::Paused));
    assert_eq!(spawned.pane, None);
    assert_eq!(creates(&fixture.calls()).len(), before);
    assert_eq!(fixture.task(3).retry_of, Some(2));
}

#[test]
fn a_rerun_ending_says_which_task_it_repeats() {
    let mut child = row(7, Some(1), TaskState::Done);
    child.role = Some("code".into());
    child.retry_of = Some(3);
    assert_eq!(
        line(&[child]),
        "[ofa task 7 code done, re-run of 3] Read the report with: ofa task show 7"
    );
}
