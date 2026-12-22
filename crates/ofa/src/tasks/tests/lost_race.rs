//! A launch that lost its `starting` to `running` race to something else
//! removes its worktree only when nothing came of it: the task was
//! cancelled, or failed without a report. A task its agent reported on, or
//! one that cannot be read, keeps it.
use super::*;
use crate::ledger::{Reason, ReasonChange};
use crate::tasks::launch::keeps_worktree;

/// Spawns child 2 under a running root, changing it with `change` while
/// its agent starts.
fn race(fixture: &Fixture, change: impl FnOnce(&mut Store)) -> Result<Spawned> {
    fixture.root(limits(3, 12, 2));
    fixture.gated(
        "agent start",
        || fixture.spawn("p1", role("code", "a")),
        || change(&mut fixture.store()),
    )
}

fn removed(fixture: &Fixture) -> bool {
    fixture
        .calls()
        .contains(&"worktree remove --workspace w12 --force".to_owned())
}

#[test]
fn a_launch_lost_meanwhile_loses_its_worktree() {
    let fixture = Fixture::new("");
    let result = race(&fixture, |store| {
        let lost = store.transition(
            2,
            &[TaskState::Starting],
            TaskState::Failed,
            ReasonChange::Set(Reason::LaunchLost),
            chrono::Utc::now(),
        );
        assert!(lost.unwrap());
    });
    assert!(result.is_err());
    assert_eq!(state(&fixture, 2), TaskState::Failed);
    assert!(removed(&fixture));
}

#[test]
fn a_task_that_reported_meanwhile_keeps_its_worktree() {
    for status in [ReportStatus::Done, ReportStatus::Failed] {
        let fixture = Fixture::new("");
        let result = race(&fixture, |store| {
            let closed = store.close(
                2,
                &[TaskState::Starting, TaskState::Running],
                status,
                "quick",
                true,
                chrono::Utc::now(),
            );
            assert!(matches!(
                closed.unwrap(),
                crate::ledger::Closed::Reported(_)
            ));
        });
        result.unwrap();
        assert!(!removed(&fixture), "{status:?}: {:?}", fixture.calls());
        assert!(fixture.task(2).worktree.is_some());
    }
}

#[test]
fn what_keeps_a_worktree_after_a_lost_race() {
    assert!(keeps_worktree(&Err(crate::ledger::Error::NoStateDirectory)));
    assert!(keeps_worktree(&Ok(None)));
    let mut task = watch::row(2, Some(1), TaskState::Cancelled);
    assert!(!keeps_worktree(&Ok(Some(task.clone()))));
    task.state = TaskState::Failed;
    assert!(!keeps_worktree(&Ok(Some(task.clone()))));
    task.report_status = Some(ReportStatus::Failed);
    assert!(keeps_worktree(&Ok(Some(task.clone()))));
    task.state = TaskState::Running;
    task.report_status = None;
    assert!(keeps_worktree(&Ok(Some(task))));
}
