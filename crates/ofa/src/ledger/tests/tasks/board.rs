use super::*;

#[test]
fn trees_read_together_match_each_roots_own_reads() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let first = running_root(&mut store, &limits(5, 12, 2));
    let failed = child(&mut store, first, "claude", None).id;
    let rerun = NewTask {
        retry_of: Some(failed),
        ..new_task("claude")
    };
    let again = store.insert_child(first, &rerun, None, now()).unwrap().id;
    // A denied re-run does not count.
    let denied_of = child(&mut store, first, "codex", None).id;
    let denied = store
        .insert_child(
            first,
            &NewTask {
                retry_of: Some(denied_of),
                ..new_task("claude")
            },
            None,
            now(),
        )
        .unwrap()
        .id;
    assert!(move_to(
        &mut store,
        denied,
        TaskState::Starting,
        TaskState::Denied
    ));
    let second = running_root(&mut store, &limits(2, 4, 1));
    child(&mut store, second, "claude", None);
    assert!(store.set_paused(second, true, now()).unwrap());
    let third = running_root(&mut store, &limits(1, 1, 1));

    let trees = store.trees(2).unwrap();
    let roots: Vec<i64> = trees.iter().map(|tree| tree.root).collect();
    assert_eq!(roots, [third, second]);
    let all = store.trees(50).unwrap();
    assert_eq!(all.len(), 3);
    for tree in &all {
        assert_eq!(tree.tasks, store.tasks_of_root(tree.root).unwrap());
        assert_eq!(tree.limits, store.limits(tree.root).unwrap());
        assert_eq!(tree.paused, store.is_paused(tree.root).unwrap());
        for task in &tree.tasks {
            assert_eq!(
                tree.retried.contains(&task.id),
                store.retried(task.id).unwrap().is_some(),
                "task {}",
                task.id
            );
        }
    }
    let first_tree = all.iter().find(|tree| tree.root == first).unwrap();
    assert_eq!(
        first_tree.retried.iter().copied().collect::<Vec<_>>(),
        [failed]
    );
    assert!(first_tree.tasks.iter().any(|task| task.id == again));
}

#[test]
fn a_tree_read_together_keeps_the_per_root_cap() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(5, 12, 2));
    let mut connection = Connection::open(dir.path().join("ledger.sqlite3")).unwrap();
    let transaction = connection.transaction().unwrap();
    for _ in 0..MAX_TASKS_PER_ROOT + 5 {
        transaction
            .execute(
                "INSERT INTO tasks (root_id, parent_id, repo, title, prompt, kind, state, \
                 depth, created_at, updated_at) \
                 VALUES (?1, ?1, '/work/app', 't', 'p', 'claude', 'done', 1, 0, 0)",
                [root],
            )
            .unwrap();
    }
    transaction.commit().unwrap();
    let trees = store.trees(10).unwrap();
    assert_eq!(trees[0].tasks.len(), MAX_TASKS_PER_ROOT);
    assert_eq!(trees[0].tasks, store.tasks_of_root(root).unwrap());
}
