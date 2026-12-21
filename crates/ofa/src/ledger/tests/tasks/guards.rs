use super::*;
use crate::ledger::tasks::Error as TaskError;

#[test]
fn after_cannot_wait_on_an_ancestor_through_its_chain() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(5, 12, 3));
    let parent = child(&mut store, root, "claude", None).id;
    assert!(move_to(
        &mut store,
        parent,
        TaskState::Starting,
        TaskState::Running
    ));
    // The root queues a task after the parent; a child of the parent that
    // waits on it would wait on its own parent.
    let waiting = child(&mut store, root, "claude", Some(parent));
    assert_eq!(waiting.state, TaskState::Queued);
    let error = store
        .insert_child(parent, &new_task("claude"), Some(waiting.id), now())
        .unwrap_err();
    assert!(
        matches!(
            tasks_error(&error),
            TaskError::AfterWaitsOnAncestor { after, ancestor }
                if *after == waiting.id && *ancestor == parent
        ),
        "{error:?}"
    );
    assert_eq!(store.children(parent).unwrap().len(), 0);
}

#[test]
fn a_queued_child_waits_for_its_after_task_to_be_done() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(3, 12, 2));
    let design = child(&mut store, root, "codex", None).id;
    let code = child(&mut store, root, "claude", Some(design)).id;
    // A slot is free, but the design is still starting.
    assert!(!store.promote_queued(code, now()).unwrap());
    assert!(move_to(
        &mut store,
        design,
        TaskState::Starting,
        TaskState::Running
    ));
    assert!(!store.promote_queued(code, now()).unwrap());
    assert_eq!(state(&store, code), TaskState::Queued);
    assert!(report(
        &mut store,
        design,
        TaskState::Running,
        ReportStatus::Done
    ));
    assert!(store.promote_queued(code, now()).unwrap());
}

#[test]
fn a_queued_child_of_a_finished_parent_never_starts() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(3, 12, 2));
    let design = child(&mut store, root, "codex", None).id;
    let code = child(&mut store, root, "claude", Some(design)).id;
    assert!(report(
        &mut store,
        design,
        TaskState::Starting,
        ReportStatus::Done
    ));
    assert!(move_to(
        &mut store,
        root,
        TaskState::Running,
        TaskState::Done
    ));
    assert!(!store.promote_queued(code, now()).unwrap());
    assert_eq!(state(&store, code), TaskState::Queued);
}

#[test]
fn corrupt_cycles_do_not_hang_the_after_check() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(5, 12, 3));
    let parent = child(&mut store, root, "claude", None).id;
    assert!(move_to(
        &mut store,
        parent,
        TaskState::Starting,
        TaskState::Running
    ));
    let left = child(&mut store, root, "claude", None).id;
    let right = child(&mut store, root, "claude", None).id;
    // A parent cycle (root under parent) and an `after` cycle (left and
    // right waiting on each other), neither of which the store would write.
    for (sql, params) in [
        (
            "UPDATE tasks SET parent_id = ?2 WHERE id = ?1",
            [root, parent],
        ),
        (
            "UPDATE tasks SET after_id = ?2 WHERE id = ?1",
            [left, right],
        ),
        (
            "UPDATE tasks SET after_id = ?2 WHERE id = ?1",
            [right, left],
        ),
    ] {
        assert_eq!(
            store
                .connection
                .execute(sql, rusqlite::params_from_iter(params))
                .unwrap(),
            1
        );
    }
    let placed = child(&mut store, parent, "claude", Some(left));
    assert_eq!(placed.state, TaskState::Queued);
    let error = store
        .insert_child(parent, &new_task("claude"), Some(root), now())
        .unwrap_err();
    assert!(
        matches!(tasks_error(&error), TaskError::AfterIsAncestor { after } if *after == root),
        "{error:?}"
    );
}
