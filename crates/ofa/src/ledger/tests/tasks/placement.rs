use super::*;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

#[test]
fn each_limit_sends_the_request_to_approval_with_its_reason() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);

    let root = running_root(&mut store, &limits(3, 12, 1));
    let placed = child(&mut store, root, "gemini", None);
    assert_eq!(
        (placed.state, placed.reason),
        (TaskState::AwaitingApproval, Some(Reason::KindNotAllowed))
    );
    let first = child(&mut store, root, "claude", None);
    assert!(move_to(
        &mut store,
        first.id,
        TaskState::Starting,
        TaskState::Running
    ));
    let placed = child(&mut store, first.id, "claude", None);
    assert_eq!(placed.reason, Some(Reason::MaxDepth));
    assert_eq!(task(&store, placed.id).depth, 2);

    let root = running_root(&mut store, &limits(1, 12, 2));
    assert_eq!(
        child(&mut store, root, "claude", None).state,
        TaskState::Starting
    );
    let placed = child(&mut store, root, "codex", None);
    assert_eq!(
        (placed.state, placed.reason),
        (TaskState::AwaitingApproval, Some(Reason::MaxRunning))
    );

    let root = running_root(&mut store, &limits(10, 2, 2));
    child(&mut store, root, "claude", None);
    child(&mut store, root, "claude", None);
    let placed = child(&mut store, root, "claude", None);
    assert_eq!(placed.reason, Some(Reason::MaxTotal));
    // Requests waiting for approval do not use up the total.
    let placed = child(&mut store, root, "claude", None);
    assert_eq!(placed.reason, Some(Reason::MaxTotal));
    assert_eq!(state(&store, placed.id), TaskState::AwaitingApproval);
}

#[test]
fn children_cancelled_by_a_failed_dependency_do_not_use_up_the_total() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(10, 2, 2));
    let failed = child(&mut store, root, "claude", None).id;
    assert!(report(
        &mut store,
        failed,
        TaskState::Starting,
        ReportStatus::Failed
    ));
    for _ in 0..3 {
        let doomed = child(&mut store, root, "claude", Some(failed));
        assert_eq!(doomed.reason, Some(Reason::DependencyFailed));
    }
    // One of two used, by the child that ran.
    assert_eq!(
        child(&mut store, root, "claude", None).state,
        TaskState::Starting
    );
    assert_eq!(
        child(&mut store, root, "claude", None).reason,
        Some(Reason::MaxTotal)
    );
}

#[test]
fn after_queues_until_its_task_reports_and_cancels_on_a_failed_one() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(1, 12, 2));
    let design = child(&mut store, root, "codex", None);
    // Queued even though the one running slot is taken.
    let code = child(&mut store, root, "claude", Some(design.id));
    assert_eq!((code.state, code.reason), (TaskState::Queued, None));
    assert_eq!(task(&store, code.id).after_id, Some(design.id));
    assert_eq!(task(&store, code.id).started_at, None);

    assert!(report(
        &mut store,
        design.id,
        TaskState::Starting,
        ReportStatus::Done
    ));
    let review = child(&mut store, root, "claude", Some(design.id));
    assert_eq!(review.state, TaskState::Starting);

    let failing = child(&mut store, root, "claude", None);
    assert_eq!(failing.reason, Some(Reason::MaxRunning));
    assert!(move_to(
        &mut store,
        failing.id,
        TaskState::AwaitingApproval,
        TaskState::Denied
    ));
    let doomed = child(&mut store, root, "claude", Some(failing.id));
    assert_eq!(
        (doomed.state, doomed.reason),
        (TaskState::Cancelled, Some(Reason::DependencyFailed))
    );
    // The caller learns it from the answer; no notice is owed.
    assert!(task(&store, doomed.id).notice_delivered);
}

#[test]
fn a_queued_child_starts_only_when_a_running_slot_is_free() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(1, 12, 2));
    let design = child(&mut store, root, "codex", None).id;
    let code = child(&mut store, root, "claude", Some(design)).id;
    let other = child(&mut store, root, "claude", None);
    assert_eq!(other.reason, Some(Reason::MaxRunning));
    // A queued child never starts by a plain state change.
    for to in [TaskState::Starting, TaskState::Running] {
        assert!(!move_to(&mut store, code, TaskState::Queued, to));
    }
    // Not queued: nothing to promote.
    assert!(!store.promote_queued(design, now()).unwrap());
    assert!(!store.promote_queued(other.id, now()).unwrap());

    assert!(report(
        &mut store,
        design,
        TaskState::Starting,
        ReportStatus::Done
    ));
    // The user approves another child first: its dependency is done, but
    // the one running slot is taken, so it stays queued.
    assert!(
        store
            .transition(
                other.id,
                &[TaskState::AwaitingApproval],
                TaskState::Starting,
                ReasonChange::Clear,
                now()
            )
            .unwrap()
    );
    assert!(!store.promote_queued(code, now()).unwrap());
    assert_eq!(state(&store, code), TaskState::Queued);

    assert!(report(
        &mut store,
        other.id,
        TaskState::Starting,
        ReportStatus::Done
    ));
    assert!(store.promote_queued(code, now()).unwrap());
    let started = task(&store, code);
    assert_eq!(started.state, TaskState::Starting);
    assert!(started.started_at.is_some());
    assert!(!store.promote_queued(code, now()).unwrap());
}

#[test]
fn a_child_needs_an_active_parent_and_an_after_task_in_its_root() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(3, 12, 2));
    let other = running_root(&mut store, &limits(3, 12, 2));
    let elsewhere = child(&mut store, other, "claude", None);
    let error = store
        .insert_child(root, &new_task("claude"), Some(elsewhere.id), now())
        .unwrap_err();
    assert!(matches!(
        tasks_error(&error),
        crate::ledger::tasks::Error::AfterOutsideRoot { .. }
    ));
    let error = store
        .insert_child(9999, &new_task("claude"), None, now())
        .unwrap_err();
    assert!(matches!(
        tasks_error(&error),
        crate::ledger::tasks::Error::NotFound { id: 9999 }
    ));
    assert!(move_to(
        &mut store,
        root,
        TaskState::Running,
        TaskState::Done
    ));
    let error = store
        .insert_child(root, &new_task("claude"), None, now())
        .unwrap_err();
    assert!(matches!(
        tasks_error(&error),
        crate::ledger::tasks::Error::ParentNotActive {
            state: TaskState::Done,
            ..
        }
    ));
}

#[test]
fn after_cannot_be_the_parent_or_an_ancestor() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(5, 12, 3));
    let middle = child(&mut store, root, "claude", None).id;
    let sibling = child(&mut store, root, "claude", None).id;
    assert!(move_to(
        &mut store,
        middle,
        TaskState::Starting,
        TaskState::Running
    ));
    for after in [middle, root] {
        let error = store
            .insert_child(middle, &new_task("claude"), Some(after), now())
            .unwrap_err();
        assert!(
            matches!(
                tasks_error(&error),
                crate::ledger::tasks::Error::AfterIsAncestor { after: found } if *found == after
            ),
            "{after}: {error:?}"
        );
    }
    assert_eq!(store.children(middle).unwrap().len(), 0);
    // A sibling of the parent is fine.
    let placed = child(&mut store, middle, "claude", Some(sibling));
    assert_eq!(placed.state, TaskState::Queued);
}

#[test]
fn a_root_holds_a_bounded_number_of_tasks() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(0, 0, 2));
    for _ in 1..MAX_TASKS_PER_ROOT {
        child(&mut store, root, "claude", None);
    }
    let error = store
        .insert_child(root, &new_task("claude"), None, now())
        .unwrap_err();
    assert!(matches!(
        tasks_error(&error),
        crate::ledger::tasks::Error::TooManyTasks { .. }
    ));
    assert_eq!(store.tasks_of_root(root).unwrap().len(), MAX_TASKS_PER_ROOT);
}

/// A third connection holds the write lock until both writers are blocked
/// on it inside `insert_child`, so both decide only after it is released.
#[test]
fn two_connections_racing_for_the_last_slot_never_both_start() {
    let dir = tempfile::tempdir().unwrap();
    let mut first = open(&dir);
    let mut second = open(&dir);
    let root = running_root(&mut first, &limits(1, 12, 2));
    let blocked = [
        Arc::new(AtomicBool::new(false)),
        Arc::new(AtomicBool::new(false)),
    ];
    for (store, flag) in [&mut first, &mut second].into_iter().zip(&blocked) {
        let flag = Arc::clone(flag);
        store
            .connection
            .busy_handler(Some(move |tries: i32| {
                flag.store(true, Ordering::SeqCst);
                std::thread::sleep(std::time::Duration::from_millis(1));
                tries < 5_000
            }))
            .unwrap();
    }
    let gate = Connection::open(dir.path().join("ledger.sqlite3")).unwrap();
    gate.execute_batch("BEGIN IMMEDIATE").unwrap();
    let (a, b) = std::thread::scope(|scope| {
        let a = scope.spawn(|| child(&mut first, root, "claude", None));
        let b = scope.spawn(|| child(&mut second, root, "claude", None));
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !blocked.iter().all(|flag| flag.load(Ordering::SeqCst)) {
            assert!(
                std::time::Instant::now() < deadline,
                "writers never blocked"
            );
            std::thread::yield_now();
        }
        gate.execute_batch("COMMIT").unwrap();
        (a.join().unwrap(), b.join().unwrap())
    });
    let started = [a, b]
        .iter()
        .filter(|placed| placed.state == TaskState::Starting)
        .count();
    assert_eq!(started, 1);
    let starting = first
        .children(root)
        .unwrap()
        .iter()
        .filter(|task| task.state == TaskState::Starting)
        .count();
    assert_eq!(starting, 1);
}
