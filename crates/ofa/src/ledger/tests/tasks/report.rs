use super::*;

const OPEN: [TaskState; 2] = [TaskState::Starting, TaskState::Running];

fn close(store: &mut Store, id: i64, status: ReportStatus, cancel: bool) -> Closed {
    store.close(id, &OPEN, status, "ok", cancel, now()).unwrap()
}

/// A running root with a running child `2`, its running grandchild `3`,
/// and a second child `4` waiting for approval.
fn tree(store: &mut Store) -> i64 {
    let root = running_root(store, &limits(3, 12, 2));
    let child = child(store, root, "claude", None).id;
    assert!(move_to(
        store,
        child,
        TaskState::Starting,
        TaskState::Running
    ));
    let grandchild = super::child(store, child, "claude", None).id;
    assert!(move_to(
        store,
        grandchild,
        TaskState::Starting,
        TaskState::Running
    ));
    let waiting = super::child(store, root, "gemini", None);
    assert_eq!(waiting.state, TaskState::AwaitingApproval);
    root
}

#[test]
fn a_report_with_open_sub_tasks_changes_nothing_unless_they_are_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = tree(&mut store);
    assert_eq!(
        close(&mut store, root, ReportStatus::Done, false),
        Closed::OpenChildren(vec![2, 3, 4])
    );
    for id in [root, 2, 3] {
        assert_eq!(state(&store, id), TaskState::Running);
    }
    assert_eq!(task(&store, root).report, None);
}

#[test]
fn cancelling_reaches_grandchildren_and_returns_them_as_they_were() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = tree(&mut store);
    let Closed::Reported(cancelled) = close(&mut store, root, ReportStatus::Failed, true) else {
        panic!("not reported");
    };
    assert_eq!(
        cancelled
            .iter()
            .map(|task| (task.id, task.state))
            .collect::<Vec<_>>(),
        [
            (2, TaskState::Running),
            (3, TaskState::Running),
            (4, TaskState::AwaitingApproval)
        ]
    );
    assert_eq!(state(&store, root), TaskState::Failed);
    for id in [2, 3, 4] {
        assert_eq!(state(&store, id), TaskState::Cancelled);
    }
    // The reported task can no longer start sub-tasks.
    let refused = store
        .insert_child(root, &new_task("claude"), None, now())
        .unwrap_err();
    assert!(matches!(
        tasks_error(&refused),
        crate::ledger::tasks::Error::ParentNotActive { .. }
    ));
}

#[test]
fn only_the_reported_tasks_subtree_is_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = tree(&mut store);
    let Closed::Reported(cancelled) = close(&mut store, 2, ReportStatus::Done, true) else {
        panic!("not reported");
    };
    assert_eq!(
        cancelled.iter().map(|task| task.id).collect::<Vec<_>>(),
        [3]
    );
    assert_eq!(state(&store, 4), TaskState::AwaitingApproval);
    assert_eq!(state(&store, root), TaskState::Running);
    // A task no longer open is not reported again.
    assert_eq!(
        close(&mut store, 2, ReportStatus::Done, true),
        Closed::NotOpen
    );
}

#[test]
fn the_company_a_root_was_authorized_under_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = store
        .insert_root(&new_task("claude"), &limits(3, 12, 2), Some("acme"), now())
        .unwrap();
    assert_eq!(store.company(root).unwrap().as_deref(), Some("acme"));
    let other = running_root(&mut store, &limits(3, 12, 2));
    assert_eq!(store.company(other).unwrap(), None);
    assert_eq!(store.company(99).unwrap(), None);
    let long = "a".repeat(MAX_NAME_BYTES + 1);
    assert!(
        store
            .insert_root(&new_task("claude"), &limits(3, 12, 2), Some(&long), now())
            .is_err()
    );
}

#[test]
fn allowed_kinds_match_whatever_their_case() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let mut wanted = limits(3, 12, 2);
    wanted.allowed_kinds = vec!["Claude".into()];
    let root = running_root(&mut store, &wanted);
    assert_eq!(
        child(&mut store, root, "claude", None).state,
        TaskState::Starting
    );
}
