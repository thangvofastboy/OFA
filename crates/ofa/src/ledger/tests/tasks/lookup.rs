use super::*;

#[test]
fn a_pane_finds_its_newest_open_task_in_the_same_host_and_session() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(5, 12, 2));
    let pane = |pane: &str, host: Option<&str>, session: Option<&str>| Launch {
        pane: Some(pane.into()),
        host: host.map(Into::into),
        session: session.map(Into::into),
        ..Launch::default()
    };
    store
        .set_launch(root, &pane("p1", None, None), now())
        .unwrap();
    let old = child(&mut store, root, "claude", None).id;
    store
        .set_launch(old, &pane("p2", None, None), now())
        .unwrap();
    assert!(report(
        &mut store,
        old,
        TaskState::Starting,
        ReportStatus::Done
    ));
    let new = child(&mut store, root, "claude", None).id;
    store
        .set_launch(new, &pane("p2", None, None), now())
        .unwrap();
    let remote = child(&mut store, root, "claude", None).id;
    store
        .set_launch(remote, &pane("p2", Some("box"), None), now())
        .unwrap();
    let named = child(&mut store, root, "claude", None).id;
    store
        .set_launch(named, &pane("p2", None, Some("work")), now())
        .unwrap();
    let remote_named = child(&mut store, root, "claude", None).id;
    store
        .set_launch(remote_named, &pane("p2", Some("box"), Some("work")), now())
        .unwrap();

    let found = |host: Option<&str>, session: Option<&str>, pane: &str| {
        store
            .task_by_pane(host, session, pane)
            .unwrap()
            .map(|task| task.id)
    };
    assert_eq!(found(None, None, "p1"), Some(root));
    assert_eq!(found(None, None, "p2"), Some(new));
    assert_eq!(found(Some("box"), None, "p2"), Some(remote));
    assert_eq!(found(None, Some("work"), "p2"), Some(named));
    assert_eq!(found(Some("box"), Some("work"), "p2"), Some(remote_named));
    assert_eq!(found(Some("other"), None, "p2"), None);
    assert_eq!(found(None, Some("other"), "p2"), None);
    assert_eq!(found(None, Some("work"), "p1"), None);
    assert_eq!(found(None, None, "p9"), None);
}

/// Sets every task of `root` to `state`, last changed at `at`.
fn backdate(store: &Store, root: i64, state: Option<TaskState>, at: i64) {
    store
        .connection
        .execute(
            "UPDATE tasks SET state = COALESCE(?1, state), updated_at = ?2 WHERE root_id = ?3",
            rusqlite::params![state.map(TaskState::as_str), at, root],
        )
        .unwrap();
}

#[test]
fn a_new_root_prunes_a_bounded_batch_of_old_finished_roots_with_their_children() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let old = (now() - Duration::days(91)).timestamp_millis();
    // Every root first: each new root prunes, so backdating comes last.
    let finished_root = |store: &mut Store| {
        let root = running_root(store, &limits(3, 12, 2));
        let child = child(store, root, "claude", None).id;
        (root, child)
    };
    let finished: Vec<i64> = (0..PRUNE_BATCH + 4)
        .map(|_| finished_root(&mut store).0)
        .collect();
    let (busy, busy_child) = finished_root(&mut store);
    let (touched, touched_child) = finished_root(&mut store);
    let open_root = running_root(&mut store, &limits(3, 12, 2));
    let recent = running_root(&mut store, &limits(3, 12, 2));
    for root in &finished {
        backdate(&store, *root, Some(TaskState::Done), old);
    }
    // A finished root whose child still runs, or changed lately, stays.
    backdate(&store, busy, None, old);
    store
        .connection
        .execute(
            "UPDATE tasks SET state = 'done' WHERE id = ?1",
            rusqlite::params![busy],
        )
        .unwrap();
    assert_eq!(state(&store, busy_child), TaskState::Starting);
    backdate(&store, touched, Some(TaskState::Done), old);
    store
        .connection
        .execute(
            "UPDATE tasks SET updated_at = ?1 WHERE id = ?2",
            rusqlite::params![now().timestamp_millis(), touched_child],
        )
        .unwrap();
    backdate(&store, open_root, None, old);
    assert!(move_to(
        &mut store,
        recent,
        TaskState::Running,
        TaskState::Done
    ));

    let fresh = store
        .insert_root(&new_task("claude"), &limits(3, 12, 2), None, now())
        .unwrap();
    let kept: Vec<i64> = store
        .roots(100)
        .unwrap()
        .iter()
        .map(|task| task.id)
        .collect();
    for root in &finished[..PRUNE_BATCH] {
        assert!(!kept.contains(root));
        assert!(store.tasks_of_root(*root).unwrap().is_empty());
        assert_eq!(store.limits(*root).unwrap(), None);
    }
    for root in finished[PRUNE_BATCH..]
        .iter()
        .chain([&busy, &touched, &open_root, &recent, &fresh])
    {
        assert!(kept.contains(root), "{root}: {kept:?}");
    }
    assert_eq!(store.tasks_of_root(busy).unwrap().len(), 2);
    assert_eq!(
        count(&store, "SELECT COUNT(*) FROM task_limits"),
        kept.len() as i64
    );
}
