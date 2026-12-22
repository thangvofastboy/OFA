use super::*;

#[test]
fn a_state_change_wins_once_and_terminal_states_are_never_rewritten() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(3, 12, 2));
    let id = child(&mut store, root, "claude", None).id;
    assert!(move_to(
        &mut store,
        id,
        TaskState::Starting,
        TaskState::Running
    ));
    assert!(!move_to(
        &mut store,
        id,
        TaskState::Starting,
        TaskState::Running
    ));
    assert!(move_to(
        &mut store,
        id,
        TaskState::Running,
        TaskState::FinishedUnreported
    ));
    for to in TaskState::ALL {
        assert!(
            !store
                .transition(id, TaskState::ALL, *to, ReasonChange::Clear, now())
                .unwrap()
        );
    }
    assert!(!reported(store.close(
        id,
        TaskState::ALL,
        ReportStatus::Done,
        "late",
        true,
        now()
    )));
    let task = task(&store, id);
    assert_eq!(
        (task.state, task.report),
        (TaskState::FinishedUnreported, None)
    );
}

#[test]
fn a_change_may_leave_any_of_several_states() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(1, 12, 2));
    let running = child(&mut store, root, "claude", None).id;
    let waiting = child(&mut store, root, "claude", None).id;
    let queued = child(&mut store, root, "claude", Some(running)).id;
    let open = [
        TaskState::Queued,
        TaskState::AwaitingApproval,
        TaskState::Starting,
        TaskState::Running,
    ];
    for id in [waiting, queued] {
        assert!(
            store
                .transition(id, &open, TaskState::Cancelled, ReasonChange::Keep, now())
                .unwrap()
        );
    }
    assert!(reported(store.close(
        running,
        &open,
        ReportStatus::Done,
        "ok",
        true,
        now()
    )));
    // Only the listed states are left.
    let other = child(&mut store, root, "claude", None).id;
    assert!(
        !store
            .transition(
                other,
                &[TaskState::Queued, TaskState::Running],
                TaskState::Cancelled,
                ReasonChange::Keep,
                now()
            )
            .unwrap()
    );
    assert_eq!(state(&store, other), TaskState::Starting);
    assert!(
        !store
            .transition(other, &[], TaskState::Cancelled, ReasonChange::Keep, now())
            .unwrap()
    );
}

#[test]
fn a_change_keeps_clears_or_sets_the_reason() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(0, 12, 2));
    let mut waiting = || {
        let placed = child(&mut store, root, "claude", None);
        assert_eq!(placed.reason, Some(Reason::MaxRunning));
        placed.id
    };
    let (denied, approved, cancelled) = (waiting(), waiting(), waiting());
    let mut change = |id, from, to, reason| {
        assert!(store.transition(id, &[from], to, reason, now()).unwrap());
    };
    change(
        denied,
        TaskState::AwaitingApproval,
        TaskState::Denied,
        ReasonChange::Keep,
    );
    change(
        approved,
        TaskState::AwaitingApproval,
        TaskState::Starting,
        ReasonChange::Clear,
    );
    change(
        cancelled,
        TaskState::AwaitingApproval,
        TaskState::Starting,
        ReasonChange::Clear,
    );
    // Cancelled after approval: the old limit is no longer why.
    change(
        cancelled,
        TaskState::Starting,
        TaskState::Cancelled,
        ReasonChange::Set(Reason::DependencyFailed),
    );
    assert_eq!(task(&store, denied).reason, Some(Reason::MaxRunning));
    assert_eq!(task(&store, approved).reason, None);
    assert_eq!(
        task(&store, cancelled).reason,
        Some(Reason::DependencyFailed)
    );
}

#[test]
fn started_at_is_set_on_first_start_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = store
        .insert_root(&new_task("claude"), &limits(0, 12, 2), None, now())
        .unwrap();
    let root_started = task(&store, root).started_at;
    assert!(root_started.is_some());
    assert!(move_to(
        &mut store,
        root,
        TaskState::Starting,
        TaskState::Running
    ));
    assert_eq!(task(&store, root).started_at, root_started);

    let waiting = child(&mut store, root, "claude", None).id;
    assert_eq!(task(&store, waiting).started_at, None);
    let approved = now() + Duration::seconds(5);
    assert!(
        store
            .transition(
                waiting,
                &[TaskState::AwaitingApproval],
                TaskState::Starting,
                ReasonChange::Clear,
                approved
            )
            .unwrap()
    );
    let first = task(&store, waiting).started_at;
    assert_eq!(
        first.map(|at| at.timestamp_millis()),
        Some(approved.timestamp_millis())
    );
    let later = approved + Duration::seconds(5);
    assert!(
        store
            .transition(
                waiting,
                &[TaskState::Starting],
                TaskState::Running,
                ReasonChange::Keep,
                later
            )
            .unwrap()
    );
    assert_eq!(task(&store, waiting).started_at, first);
}

#[test]
fn a_terminal_task_keeps_its_launch() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(3, 12, 2));
    let id = child(&mut store, root, "claude", None).id;
    let pane = |pane: &str| Launch {
        pane: Some(pane.into()),
        ..Launch::default()
    };
    assert!(store.set_launch(id, &pane("p1"), now()).unwrap());
    assert!(report(
        &mut store,
        id,
        TaskState::Starting,
        ReportStatus::Done
    ));
    assert!(!store.set_launch(id, &pane("p2"), now()).unwrap());
    assert_eq!(task(&store, id).pane.as_deref(), Some("p1"));
    assert!(!store.set_launch(9999, &pane("p2"), now()).unwrap());
}

#[test]
fn a_notice_is_marked_delivered_once_and_only_for_terminal_children() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(3, 12, 2));
    let done = child(&mut store, root, "claude", None).id;
    let open_child = child(&mut store, root, "claude", None).id;
    assert!(!store.mark_notice_delivered(open_child).unwrap());
    assert!(store.undelivered(root).unwrap().is_empty());
    assert!(report(
        &mut store,
        done,
        TaskState::Starting,
        ReportStatus::Done
    ));
    let waiting: Vec<i64> = store
        .undelivered(root)
        .unwrap()
        .iter()
        .map(|t| t.id)
        .collect();
    assert_eq!(waiting, [done]);
    assert!(store.mark_notice_delivered(done).unwrap());
    assert!(!store.mark_notice_delivered(done).unwrap());
    assert!(store.undelivered(root).unwrap().is_empty());
}
