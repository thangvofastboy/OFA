//! Pause, edited limits, re-runs and forgotten worktrees (schema step 8).
use super::*;

/// A version-7 ledger, as the hub shipped it, holding one open tree: a
/// running root, a queued child and a failed one.
fn version_7(path: &Path) {
    // The schema before step 8; fixed, since steps only append.
    let previous = 7_i64;
    let connection = Connection::open(path).unwrap();
    for step in &crate::ledger::migrate::STEPS[..previous as usize] {
        connection.execute_batch(step).unwrap();
    }
    connection
        .pragma_update(None, "user_version", previous)
        .unwrap();
    connection
        .execute_batch(
            "INSERT INTO tasks (id, root_id, parent_id, repo, title, prompt, kind, state, \
             worktree, depth, created_at, started_at, updated_at) VALUES \
             (1, 1, NULL, '/work/app', 'Ship it', 'Ship it', 'claude', 'running', '/wt/t1', 0, \
              1, 1, 1), \
             (2, 1, 1, '/work/app', 'Code it', 'Code it', 'claude', 'queued', NULL, 1, \
              2, NULL, 2), \
             (3, 1, 1, '/work/app', 'Test it', 'Test it', 'claude', 'failed', '/wt/t3', 1, \
              3, 3, 3); \
             INSERT INTO task_limits (root_id, max_running, max_total, max_depth, \
             allowed_kinds, budget_micro_usd, company) \
             VALUES (1, 3, 12, 2, '[\"claude\"]', 5000000, 'acme');",
        )
        .unwrap();
}

#[test]
fn migrating_from_version_7_keeps_the_trees_and_adds_pause_retry_and_base() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    version_7(&path);
    let mut store = Store::open(&path).unwrap();
    assert_eq!(count(&store, "PRAGMA user_version"), SCHEMA_VERSION);
    let old = task(&store, 2);
    assert_eq!(
        (old.state, old.retry_of, old.base),
        (TaskState::Queued, None, None)
    );
    assert_eq!(task(&store, 3).worktree.as_deref(), Some("/wt/t3"));
    assert_eq!(
        store.limits(1).unwrap(),
        Some(Limits {
            max_running: 3,
            max_total: 12,
            max_depth: 2,
            allowed_kinds: vec!["claude".into()],
            allowed_profiles: Vec::new(),
            budget_micro_usd: Some(5_000_000),
        })
    );
    assert_eq!(store.company(1).unwrap().as_deref(), Some("acme"));
    assert!(!store.is_paused(1).unwrap());

    // The new columns work on the migrated rows.
    assert!(store.set_paused(1, true, now()).unwrap());
    assert!(store.is_paused(1).unwrap());
    let rerun = NewTask {
        retry_of: Some(3),
        ..new_task("claude")
    };
    let placed = store.insert_child(1, &rerun, None, now()).unwrap();
    assert_eq!(
        (placed.state, placed.reason),
        (TaskState::Queued, Some(Reason::Paused))
    );
    assert_eq!(task(&store, placed.id).retry_of, Some(3));
    assert_eq!(store.retried(3).unwrap(), Some(placed.id));
    assert!(store.forget_worktree(3).unwrap());
    assert_eq!(task(&store, 3).worktree, None);
    drop(store);
    // Reopening runs no step twice.
    let store = Store::open(&path).unwrap();
    assert_eq!(count(&store, "PRAGMA user_version"), SCHEMA_VERSION);
    assert!(store.is_paused(1).unwrap());
}

#[test]
fn a_launch_records_its_base_commit_once_and_bounds_it() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(3, 12, 2));
    let id = child(&mut store, root, "claude", None).id;
    let based = Launch {
        base: Some("0123abcd".into()),
        ..Launch::default()
    };
    assert!(store.set_launch(id, &based, now()).unwrap());
    // A later partial update keeps it.
    let pane = Launch {
        pane: Some("p2".into()),
        ..Launch::default()
    };
    assert!(store.set_launch(id, &pane, now()).unwrap());
    assert_eq!(task(&store, id).base.as_deref(), Some("0123abcd"));
    let long = Launch {
        base: Some("a".repeat(MAX_NAME_BYTES + 1)),
        ..Launch::default()
    };
    let error = store.set_launch(id, &long, now()).unwrap_err();
    assert!(
        matches!(
            tasks_error(&error),
            crate::ledger::tasks::Error::TextTooLarge { column: "base", .. }
        ),
        "{error:?}"
    );
    assert_eq!(task(&store, id).base.as_deref(), Some("0123abcd"));
}

#[test]
fn a_paused_tree_queues_what_would_start_while_a_limit_still_asks_first() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(1, 12, 1));
    let first = child(&mut store, root, "claude", None);
    assert_eq!(first.state, TaskState::Starting);
    assert!(store.set_paused(root, true, now()).unwrap());

    // Over a limit: approval first, as in an unpaused tree.
    let over = child(&mut store, root, "claude", None);
    assert_eq!(
        (over.state, over.reason),
        (TaskState::AwaitingApproval, Some(Reason::MaxRunning))
    );
    let kind = child(&mut store, root, "gemini", None);
    assert_eq!(kind.reason, Some(Reason::KindNotAllowed));

    // A free slot: queued, reason paused, holding its share of the total.
    assert!(report(
        &mut store,
        first.id,
        TaskState::Starting,
        ReportStatus::Done
    ));
    let held = child(&mut store, root, "claude", None);
    assert_eq!(
        (held.state, held.reason),
        (TaskState::Queued, Some(Reason::Paused))
    );
    assert_eq!(task(&store, held.id).started_at, None);
    assert_eq!(store.tree_counts(root).unwrap(), (0, 2));

    // Behind a pending dependency it queues as it always did.
    let waits = child(&mut store, root, "claude", Some(held.id));
    assert_eq!((waits.state, waits.reason), (TaskState::Queued, None));
}

#[test]
fn resuming_clears_the_paused_reason_and_lets_queued_tasks_start() {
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
    let held = child(&mut store, root, "claude", None).id;
    assert_eq!(task(&store, held).reason, Some(Reason::Paused));

    // Paused: never promoted, whatever slots are free.
    assert!(!store.promote_queued(held, now()).unwrap());
    assert_eq!(state(&store, held), TaskState::Queued);

    let before = task(&store, root).updated_at;
    assert!(store.set_paused(root, false, now()).unwrap());
    assert!(!store.is_paused(root).unwrap());
    assert!(task(&store, root).updated_at >= before);
    let resumed = task(&store, held);
    assert_eq!((resumed.state, resumed.reason), (TaskState::Queued, None));
    // Only the paused reason is cleared; a waiting request keeps its own.
    assert_eq!(task(&store, waiting.id).reason, Some(Reason::MaxRunning));
    assert!(store.promote_queued(held, now()).unwrap());
    assert_eq!(state(&store, held), TaskState::Starting);
}

#[test]
fn promotion_clears_a_paused_reason_left_behind() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(2, 12, 2));
    assert!(store.set_paused(root, true, now()).unwrap());
    let held = child(&mut store, root, "claude", None).id;
    assert_eq!(task(&store, held).reason, Some(Reason::Paused));
    // Unpaused without the resume's cleanup: promotion clears the reason.
    store
        .connection
        .execute(
            "UPDATE task_limits SET paused = 0 WHERE root_id = ?1",
            [root],
        )
        .unwrap();
    assert!(store.promote_queued(held, now()).unwrap());
    let started = task(&store, held);
    assert_eq!((started.state, started.reason), (TaskState::Starting, None));
    assert!(started.started_at.is_some());
}

#[test]
fn approving_in_a_paused_tree_queues_and_resume_respects_the_running_limit() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(1, 12, 2));
    let busy = child(&mut store, root, "claude", None).id;
    let waiting = child(&mut store, root, "claude", None).id;
    assert_eq!(state(&store, waiting), TaskState::AwaitingApproval);
    assert!(store.set_paused(root, true, now()).unwrap());

    let placed = store
        .approve_waiting(waiting, &ProfileChange::Keep, now())
        .unwrap()
        .unwrap();
    assert_eq!(
        (placed.state, placed.reason),
        (TaskState::Queued, Some(Reason::Paused))
    );
    assert_eq!(task(&store, waiting).started_at, None);

    assert!(store.set_paused(root, false, now()).unwrap());
    // The running slot is still taken: it waits for it.
    assert!(!store.promote_queued(waiting, now()).unwrap());
    assert!(report(
        &mut store,
        busy,
        TaskState::Starting,
        ReportStatus::Done
    ));
    assert!(store.promote_queued(waiting, now()).unwrap());
    assert_eq!(state(&store, waiting), TaskState::Starting);
}

#[test]
fn only_an_open_root_is_paused() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(3, 12, 2));
    let id = child(&mut store, root, "claude", None).id;
    // A child has no limits of its own; a missing id is no root.
    assert!(!store.set_paused(id, true, now()).unwrap());
    assert!(!store.set_paused(9_999, true, now()).unwrap());
    assert!(!store.is_paused(9_999).unwrap());
    assert!(report(
        &mut store,
        root,
        TaskState::Running,
        ReportStatus::Done
    ));
    assert!(!store.set_paused(root, true, now()).unwrap());
    assert!(!store.is_paused(root).unwrap());
}

#[test]
fn set_limits_writes_only_over_the_limits_it_was_shown() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let shown = limits(3, 12, 2);
    let root = store
        .insert_root(&new_task("claude"), &shown, Some("acme"), now())
        .unwrap();
    let raised = Limits {
        max_running: 5,
        budget_micro_usd: Some(9_000_000),
        ..shown.clone()
    };
    assert!(store.set_limits(root, &shown, &raised, now()).unwrap());
    assert_eq!(store.limits(root).unwrap(), Some(raised.clone()));
    assert_eq!(store.company(root).unwrap().as_deref(), Some("acme"));

    // Another writer saved first: the stale edit is refused.
    let stale = limits(4, 12, 2);
    assert!(!store.set_limits(root, &shown, &stale, now()).unwrap());
    assert_eq!(store.limits(root).unwrap(), Some(raised.clone()));

    for zero in [limits(0, 12, 2), limits(3, 0, 2), limits(3, 12, 0)] {
        assert!(!store.set_limits(root, &raised, &zero, now()).unwrap());
    }
    let long = Limits {
        allowed_kinds: vec!["a".repeat(MAX_NAME_BYTES + 1)],
        ..raised.clone()
    };
    assert!(store.set_limits(root, &raised, &long, now()).is_err());
    // A child is not a root.
    let id = child(&mut store, root, "claude", None).id;
    assert!(store.limits(id).unwrap().is_none());
    assert!(!store.set_limits(id, &raised, &shown, now()).unwrap());
    assert_eq!(store.limits(root).unwrap(), Some(raised.clone()));

    assert!(
        store
            .transition(
                root,
                &[TaskState::Starting],
                TaskState::Cancelled,
                ReasonChange::Keep,
                now()
            )
            .unwrap()
    );
    assert!(!store.set_limits(root, &raised, &shown, now()).unwrap());
    assert_eq!(store.limits(root).unwrap(), Some(raised));
}

#[test]
fn raises_and_adds_kind_tell_a_raise_from_a_cut() {
    let old = Limits {
        budget_micro_usd: Some(1_000),
        ..limits(3, 12, 2)
    };
    let with = |change: fn(&mut Limits)| {
        let mut new = old.clone();
        change(&mut new);
        new
    };
    // (new limits, raises, adds a kind)
    let cases = [
        (old.clone(), false, false),
        (with(|l| l.max_running = 4), true, false),
        (with(|l| l.max_total = 13), true, false),
        (with(|l| l.max_depth = 3), true, false),
        (with(|l| l.max_running = 1), false, false),
        (with(|l| l.max_total = 1), false, false),
        (with(|l| l.max_depth = 1), false, false),
        (with(|l| l.budget_micro_usd = Some(2_000)), true, false),
        (with(|l| l.budget_micro_usd = Some(500)), false, false),
        (with(|l| l.budget_micro_usd = None), true, false),
        (with(|l| l.allowed_kinds.push("gemini".into())), true, true),
        (
            with(|l| l.allowed_kinds = vec!["CLAUDE".into()]),
            false,
            false,
        ),
        (with(|l| l.allowed_kinds.clear()), false, false),
        (
            with(|l| {
                l.max_running = 1;
                l.allowed_kinds.push("gemini".into());
            }),
            true,
            true,
        ),
    ];
    for (new, raises, adds) in cases {
        assert_eq!(new.raises(&old), raises, "{new:?}");
        assert_eq!(new.adds_kind(&old), adds, "{new:?}");
    }
    // Setting a budget where there was none limits spend: no raise.
    let unbudgeted = limits(3, 12, 2);
    let budgeted = Limits {
        budget_micro_usd: Some(1),
        ..unbudgeted.clone()
    };
    assert!(!budgeted.raises(&unbudgeted));
    assert!(unbudgeted.raises(&budgeted));
}

#[test]
fn forget_worktree_clears_only_a_finished_task() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(3, 12, 2));
    let id = child(&mut store, root, "claude", None).id;
    let launch = Launch {
        workspace: Some("w2".into()),
        worktree: Some("/wt/t2".into()),
        branch: Some("ofa/t2".into()),
        ..Launch::default()
    };
    assert!(store.set_launch(id, &launch, now()).unwrap());
    assert!(!store.forget_worktree(id).unwrap());
    assert_eq!(task(&store, id).worktree.as_deref(), Some("/wt/t2"));

    assert!(report(
        &mut store,
        id,
        TaskState::Starting,
        ReportStatus::Done
    ));
    let before = task(&store, id);
    assert!(store.forget_worktree(id).unwrap());
    let after = task(&store, id);
    assert_eq!((after.worktree, after.workspace), (None, None));
    // The branch stays, and the time it ended.
    assert_eq!(after.branch.as_deref(), Some("ofa/t2"));
    assert_eq!(after.updated_at, before.updated_at);
    // Nothing left to forget; nor is there a task 9999.
    assert!(!store.forget_worktree(id).unwrap());
    assert!(!store.forget_worktree(9_999).unwrap());
}

#[test]
fn retried_names_the_newest_rerun_that_was_not_denied() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(5, 12, 2));
    let failed = child(&mut store, root, "claude", None).id;
    assert_eq!(store.retried(failed).unwrap(), None);
    let rerun = |of| NewTask {
        retry_of: Some(of),
        ..new_task("claude")
    };
    let first = store
        .insert_child(root, &rerun(failed), None, now())
        .unwrap()
        .id;
    assert_eq!(store.retried(failed).unwrap(), Some(first));
    // A denied re-run never ran, so the task may be re-run again.
    assert!(move_to(
        &mut store,
        first,
        TaskState::Starting,
        TaskState::Denied
    ));
    assert_eq!(store.retried(failed).unwrap(), None);
    let second = store
        .insert_child(root, &rerun(failed), None, now())
        .unwrap()
        .id;
    let again = store
        .insert_child(root, &rerun(second), None, now())
        .unwrap()
        .id;
    assert_eq!(store.retried(failed).unwrap(), Some(second));
    assert_eq!(store.retried(second).unwrap(), Some(again));
    assert_eq!(store.retried(again).unwrap(), None);
    assert_eq!(store.retried(9_999).unwrap(), None);
}

#[test]
fn a_second_rerun_of_a_task_is_refused_as_it_is_inserted() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(5, 12, 2));
    let failed = child(&mut store, root, "claude", None).id;
    let rerun = NewTask {
        retry_of: Some(failed),
        ..new_task("claude")
    };

    // Two taps that both passed the caller's own check.
    let first = store.insert_child(root, &rerun, None, now()).unwrap().id;
    let second = store.insert_child(root, &rerun, None, now()).unwrap_err();

    assert!(
        matches!(
            tasks_error(&second),
            crate::ledger::tasks::Error::AlreadyRetried { id, by } if *id == failed && *by == first
        ),
        "{second:?}"
    );
    assert_eq!(store.tasks_of_root(root).unwrap().len(), 3);
}

#[test]
fn tree_counts_are_what_placement_enforces() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(2, 3, 2));
    assert_eq!(store.tree_counts(root).unwrap(), (0, 0));
    let first = child(&mut store, root, "claude", None).id;
    child(&mut store, root, "claude", None);
    assert_eq!(store.tree_counts(root).unwrap(), (2, 2));
    // At max_running: the next one waits, and counts toward neither.
    let over = child(&mut store, root, "claude", None);
    assert_eq!(over.reason, Some(Reason::MaxRunning));
    assert_eq!(store.tree_counts(root).unwrap(), (2, 2));
    assert!(report(
        &mut store,
        first,
        TaskState::Starting,
        ReportStatus::Done
    ));
    assert_eq!(store.tree_counts(root).unwrap(), (1, 2));
    assert_eq!(
        child(&mut store, root, "claude", None).state,
        TaskState::Starting
    );
    assert_eq!(store.tree_counts(root).unwrap(), (2, 3));
    // At max_total.
    let spent = child(&mut store, root, "claude", None);
    assert_eq!(spent.reason, Some(Reason::MaxTotal));
    assert_eq!(store.tree_counts(root).unwrap(), (2, 3));
    assert_eq!(store.tree_counts(9_999).unwrap(), (0, 0));
}
