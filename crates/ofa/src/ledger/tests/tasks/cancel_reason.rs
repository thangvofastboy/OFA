//! A reason explains a wait; a task that ends without one of its own keeps
//! none, so a cancelled task never reads as still held by a limit or a
//! pause.
use super::*;

#[test]
fn cancelling_a_waiting_task_drops_the_limit_it_waited_for() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(0, 12, 2));
    let waiting = child(&mut store, root, "claude", None);
    let orphan = child(&mut store, root, "claude", None);
    assert_eq!(waiting.reason, Some(Reason::MaxRunning));
    let from = [TaskState::AwaitingApproval];

    let cancelled = store
        .end_with_subtree(waiting.id, &from, TaskState::Cancelled, None, now())
        .unwrap();
    assert_eq!(cancelled, Some(Vec::new()));
    let ended = task(&store, waiting.id);
    assert_eq!((ended.state, ended.reason), (TaskState::Cancelled, None));

    // A reason given is still the one stored.
    let reason = Some(Reason::ParentEnded);
    assert!(
        store
            .end_with_subtree(orphan.id, &from, TaskState::Cancelled, reason, now())
            .unwrap()
            .is_some()
    );
    assert_eq!(task(&store, orphan.id).reason, reason);
}

#[test]
fn sub_tasks_cancelled_along_keep_no_wait_reason() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(1, 12, 2));
    let busy = child(&mut store, root, "claude", None).id;
    let waiting = child(&mut store, root, "claude", None);
    assert_eq!(waiting.reason, Some(Reason::MaxRunning));
    assert!(store.set_paused(root, true, now()).unwrap());
    assert!(report(
        &mut store,
        busy,
        TaskState::Starting,
        ReportStatus::Done
    ));
    let held = child(&mut store, root, "claude", None);
    assert_eq!(held.reason, Some(Reason::Paused));

    // The root's report cancels both along with it.
    assert!(report(
        &mut store,
        root,
        TaskState::Running,
        ReportStatus::Done
    ));
    for id in [waiting.id, held.id] {
        let ended = task(&store, id);
        assert_eq!((ended.state, ended.reason), (TaskState::Cancelled, None));
    }
}

#[test]
fn a_cancelled_subtree_keeps_no_paused_reason() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(1, 12, 2));
    assert!(store.set_paused(root, true, now()).unwrap());
    let held = child(&mut store, root, "claude", None);
    assert_eq!(held.reason, Some(Reason::Paused));

    let cancelled = store
        .end_with_subtree(
            root,
            &[TaskState::Running],
            TaskState::Cancelled,
            None,
            now(),
        )
        .unwrap()
        .unwrap();
    // Returned as they were before, so the caller still sees why each waited.
    assert_eq!(
        cancelled
            .iter()
            .map(|task| (task.id, task.reason))
            .collect::<Vec<_>>(),
        [(held.id, Some(Reason::Paused))]
    );
    let ended = task(&store, held.id);
    assert_eq!((ended.state, ended.reason), (TaskState::Cancelled, None));
    assert_eq!(task(&store, root).reason, None);
}
