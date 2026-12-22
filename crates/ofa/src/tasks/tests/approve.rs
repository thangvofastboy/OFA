use super::*;
use crate::ledger::Reason;

#[test]
fn approval_starts_a_waiting_child_over_the_kind_limit() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("gemini", "Try it")).unwrap();
    let approved = fixture.with(|env| approve(env, 2, None)).unwrap();
    assert_eq!(
        (
            approved.state,
            approved.pane.as_deref(),
            approved.branch.as_deref()
        ),
        (TaskState::Running, Some("p2"), Some("ofa/t2-gemini"))
    );
    assert!(
        fixture
            .calls()
            .iter()
            .any(|call| call.ends_with(" --kind gemini --pane p2 --timeout 90000"))
    );
    assert_eq!(
        fixture.timeline(2),
        [TimelineKind::TaskSpawned, TimelineKind::TaskApproved]
    );
    let again = fixture.with(|env| approve(env, 2, None)).unwrap_err();
    assert!(matches!(again, Error::NotWaiting { id: 2 }));
}

#[test]
fn approval_rechecks_the_total_and_keeps_the_request_waiting() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 1, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    let waiting = fixture.spawn("p1", kind("gemini", "b")).unwrap();
    assert_eq!(waiting.reason, Some(Reason::KindNotAllowed));
    let creates_before = creates(&fixture.calls()).len();
    let still = fixture.with(|env| approve(env, 3, None)).unwrap();
    assert_eq!(
        (still.state, still.reason, still.pane),
        (TaskState::AwaitingApproval, Some(Reason::MaxTotal), None)
    );
    assert_eq!(fixture.task(3).reason, Some(Reason::MaxTotal));
    assert_eq!(creates(&fixture.calls()).len(), creates_before);
    assert_eq!(fixture.timeline(3), [TimelineKind::TaskSpawned]);
}

#[test]
fn approval_queues_behind_a_pending_after_task() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("design", "a")).unwrap();
    fixture
        .spawn(
            "p1",
            SpawnRequest {
                after: Some(2),
                ..kind("gemini", "b")
            },
        )
        .unwrap();
    let queued = fixture.with(|env| approve(env, 3, None)).unwrap();
    assert_eq!((queued.state, queued.reason), (TaskState::Queued, None));
    assert_eq!(creates(&fixture.calls()).len(), 2);
}

#[test]
fn denial_ends_a_waiting_request_once() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("gemini", "Try it")).unwrap();
    fixture.with(|env| deny(env, 2)).unwrap();
    let denied = fixture.task(2);
    assert_eq!(denied.state, TaskState::Denied);
    assert_eq!(denied.reason, Some(Reason::KindNotAllowed));
    assert!(!denied.notice_delivered);
    assert_eq!(
        fixture.timeline(2),
        [TimelineKind::TaskSpawned, TimelineKind::TaskDenied]
    );
    assert!(matches!(
        fixture.with(|env| deny(env, 2)).unwrap_err(),
        Error::NotWaiting { id: 2 }
    ));
    assert!(matches!(
        fixture.with(|env| approve(env, 2, None)).unwrap_err(),
        Error::NotWaiting { id: 2 }
    ));
    assert!(matches!(
        fixture.with(|env| deny(env, 1)).unwrap_err(),
        Error::NotWaiting { id: 1 }
    ));
}

#[test]
fn approval_is_refused_once_the_parent_has_ended() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("gemini", "Try it")).unwrap();
    // A report would cancel the waiting child with it; a supervisor that
    // ends unreported leaves it waiting.
    assert!(
        fixture
            .store()
            .transition(
                1,
                &[TaskState::Running],
                TaskState::FinishedUnreported,
                crate::ledger::ReasonChange::Keep,
                chrono::Utc::now(),
            )
            .unwrap()
    );
    let refused = fixture.with(|env| approve(env, 2, None)).unwrap_err();
    assert!(
        matches!(&refused, Error::Ledger(crate::ledger::Error::Tasks(_))),
        "{refused:?}"
    );
    assert_eq!(state(&fixture, 2), TaskState::AwaitingApproval);
    assert_eq!(creates(&fixture.calls()).len(), 1);
}
