use super::*;
use crate::{company::Effort, teleport::AgentKind};

#[test]
fn migrating_from_version_6_keeps_rows_and_adds_the_task_tables() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    // The schema before the task tables; fixed, since steps only append.
    let previous = 6_i64;
    {
        let connection = Connection::open(&path).unwrap();
        for step in &crate::ledger::migrate::STEPS[..previous as usize] {
            connection.execute_batch(step).unwrap();
        }
        connection
            .pragma_update(None, "user_version", previous)
            .unwrap();
        connection
            .execute(
                "INSERT INTO timeline (repo_uuid, run_id, at, kind, actor, payload_json) \
                 VALUES (?1, 'r1', 1, 'dispatched', 'user', '{}')",
                [repo().hyphenated().to_string()],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO cost_samples (repo_uuid, run_id, at, model, source) \
                 VALUES ('', '', 1, 'm', 'claude')",
                [],
            )
            .unwrap();
        let tasks: i64 = connection
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE name IN ('tasks', 'task_limits')",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(tasks, 0);
    }
    let mut store = Store::open(&path).unwrap();
    assert_eq!(store.timeline(&query("r1")).unwrap().len(), 1);
    assert_eq!(count(&store, "SELECT COUNT(*) FROM cost_samples"), 1);
    assert_eq!(count(&store, "PRAGMA user_version"), SCHEMA_VERSION);
    let root = store
        .insert_root(&new_task("claude"), &limits(3, 12, 2), None, now())
        .unwrap();
    assert_eq!(store.tasks_of_root(root).unwrap().len(), 1);
}

#[test]
fn a_root_and_its_child_keep_every_field() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let mut wanted = limits(3, 12, 2);
    wanted.budget_micro_usd = Some(5_500_000);
    let root = running_root(&mut store, &wanted);
    assert_eq!(store.limits(root).unwrap(), Some(wanted));
    let new = NewTask {
        role: Some("design".into()),
        model: Some("gpt-5".into()),
        effort: Some("high".into()),
        ..new_task("codex")
    };
    let placed = store.insert_child(root, &new, None, now()).unwrap();
    assert_eq!(placed.state, TaskState::Starting);
    assert_eq!(placed.reason, None);
    let launch = Launch {
        host: Some("box".into()),
        session: Some("work".into()),
        workspace: Some("ws1".into()),
        worktree: Some("/wt/t2".into()),
        branch: Some("ofa/t2-design".into()),
        agent_name: Some("codex-1".into()),
        pane: None,
        terminal: None,
        base: Some("0123abcd".into()),
        profile: Some("work".into()),
    };
    assert!(store.set_launch(placed.id, &launch, now()).unwrap());
    // A later partial update keeps what the first one recorded.
    let pane = Launch {
        pane: Some("p7".into()),
        terminal: Some("term_7".into()),
        ..Launch::default()
    };
    assert!(store.set_launch(placed.id, &pane, now()).unwrap());
    let Task {
        id,
        root_id,
        parent_id,
        repo,
        title,
        prompt,
        role,
        kind,
        model,
        effort,
        profile,
        launch_profile,
        state,
        after_id,
        retry_of,
        host,
        session,
        workspace,
        pane,
        terminal,
        agent_name,
        worktree,
        branch,
        base,
        report,
        report_status,
        reason,
        notice_delivered,
        depth,
        created_at,
        started_at,
        updated_at,
    } = task(&store, placed.id);
    assert_eq!((id, root_id, parent_id), (placed.id, root, Some(root)));
    assert_eq!(
        (repo.as_str(), title.as_str()),
        ("/work/app", "Add CSV export")
    );
    assert_eq!(prompt, "Build it");
    assert_eq!(role.as_deref(), Some("design"));
    assert_eq!(kind, "codex");
    assert_eq!(
        (model.as_deref(), effort.as_deref()),
        (Some("gpt-5"), Some("high"))
    );
    assert_eq!(
        (state, after_id, retry_of),
        (TaskState::Starting, None, None)
    );
    assert_eq!(
        (host.as_deref(), session.as_deref(), workspace.as_deref()),
        (Some("box"), Some("work"), Some("ws1"))
    );
    assert_eq!(
        (pane.as_deref(), agent_name.as_deref()),
        (Some("p7"), Some("codex-1"))
    );
    assert_eq!(terminal.as_deref(), Some("term_7"));
    assert_eq!(worktree.as_deref(), Some("/wt/t2"));
    assert_eq!(branch.as_deref(), Some("ofa/t2-design"));
    assert_eq!(base.as_deref(), Some("0123abcd"));
    assert_eq!((profile, launch_profile.as_deref()), (None, Some("work")));
    assert_eq!((report, report_status, reason), (None, None, None));
    assert!(!notice_delivered);
    assert_eq!(depth, 1);
    assert!(started_at.is_some_and(|started| started >= created_at));
    assert!(updated_at >= created_at);
    assert_eq!(store.children(root).unwrap().len(), 1);
    assert_eq!(store.roots(10).unwrap()[0].id, root);
}

#[test]
fn every_state_list_in_sql_matches_the_enum() {
    let terminal: Vec<String> = TaskState::ALL
        .iter()
        .filter(|state| state.is_terminal())
        .map(|state| format!("'{}'", state.as_str()))
        .collect();
    assert_eq!(TERMINAL_SQL, terminal.join(", "));
    for state in TaskState::ALL {
        assert_eq!(state.as_str().parse::<TaskState>().unwrap(), *state);
    }
    for reason in Reason::ALL {
        assert_eq!(reason.as_str().parse::<Reason>().unwrap(), *reason);
    }
    for status in ReportStatus::ALL {
        assert_eq!(status.as_str().parse::<ReportStatus>().unwrap(), *status);
    }
    assert!(matches!(
        "Running".parse::<TaskState>(),
        Err(Error::Unknown {
            column: "state",
            ..
        })
    ));
}

#[test]
fn kind_and_effort_parse_into_the_types_the_launcher_takes() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(3, 12, 2));
    let effort = NewTask {
        effort: Some("xhigh".into()),
        ..new_task("codex")
    };
    let id = store.insert_child(root, &effort, None, now()).unwrap().id;
    let parsed = task(&store, id);
    assert_eq!(parsed.agent_kind().unwrap(), AgentKind::Codex);
    assert_eq!(parsed.effort_level().unwrap(), Some(Effort::Xhigh));
    assert_eq!(task(&store, root).effort_level().unwrap(), None);

    let odd = NewTask {
        effort: Some("extreme".into()),
        ..new_task("robot")
    };
    let id = store.insert_child(root, &odd, None, now()).unwrap().id;
    let parsed = task(&store, id);
    assert!(matches!(
        parsed.agent_kind(),
        Err(Error::Unknown { column: "kind", .. })
    ));
    assert!(matches!(
        parsed.effort_level(),
        Err(Error::Unknown {
            column: "effort",
            ..
        })
    ));
}

#[test]
fn names_paths_and_texts_are_bounded_in_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(10, 100, 2));
    let name = "a".repeat(MAX_NAME_BYTES);
    let long_name = "a".repeat(MAX_NAME_BYTES + 1);
    let fits = NewTask {
        role: Some(name.clone()),
        model: Some(name.clone()),
        effort: Some(name.clone()),
        repo: "a".repeat(MAX_PATH_BYTES),
        ..new_task("claude")
    };
    assert!(store.insert_child(root, &fits, None, now()).is_ok());
    let base = new_task("claude");
    let too_large: [(&str, NewTask); 6] = [
        (
            "kind",
            NewTask {
                kind: long_name.clone(),
                ..base.clone()
            },
        ),
        (
            "role",
            NewTask {
                role: Some(long_name.clone()),
                ..base.clone()
            },
        ),
        (
            "model",
            NewTask {
                model: Some(long_name.clone()),
                ..base.clone()
            },
        ),
        (
            "effort",
            NewTask {
                effort: Some(long_name.clone()),
                ..base.clone()
            },
        ),
        (
            "repo",
            NewTask {
                repo: "a".repeat(MAX_PATH_BYTES + 1),
                ..base.clone()
            },
        ),
        (
            "prompt",
            NewTask {
                prompt: "a".repeat(MAX_TEXT_BYTES + 1),
                ..base.clone()
            },
        ),
    ];
    for (column, new) in too_large {
        let error = store.insert_child(root, &new, None, now()).unwrap_err();
        assert!(
            matches!(
                tasks_error(&error),
                crate::ledger::tasks::Error::TextTooLarge { column: found, .. } if *found == column
            ),
            "{column}: {error:?}"
        );
    }

    let id = child(&mut store, root, "claude", None).id;
    let launch = |change: fn(&mut Launch, String)| {
        let mut launch = Launch::default();
        change(&mut launch, long_name.clone());
        launch
    };
    let too_large: [(&str, Launch); 6] = [
        ("host", launch(|l, v| l.host = Some(v))),
        ("session", launch(|l, v| l.session = Some(v))),
        ("workspace", launch(|l, v| l.workspace = Some(v))),
        ("pane", launch(|l, v| l.pane = Some(v))),
        ("agent_name", launch(|l, v| l.agent_name = Some(v))),
        ("branch", launch(|l, v| l.branch = Some(v))),
    ];
    for (column, launch) in too_large {
        let error = store.set_launch(id, &launch, now()).unwrap_err();
        assert!(
            matches!(
                tasks_error(&error),
                crate::ledger::tasks::Error::TextTooLarge { column: found, .. } if *found == column
            ),
            "{column}: {error:?}"
        );
    }
    let worktree = Launch {
        worktree: Some("a".repeat(MAX_PATH_BYTES + 1)),
        ..Launch::default()
    };
    assert!(store.set_launch(id, &worktree, now()).is_err());
    assert_eq!(task(&store, id).worktree, None);
}

#[test]
fn a_report_is_bounded_in_bytes() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(10, 12, 2));
    for (text, fits) in [
        ("a".repeat(MAX_TEXT_BYTES), true),
        ("a".repeat(MAX_TEXT_BYTES + 1), false),
        ("é".repeat(MAX_TEXT_BYTES / 2), true),
        ("é".repeat(MAX_TEXT_BYTES / 2 + 1), false),
    ] {
        let id = child(&mut store, root, "claude", None).id;
        let result = store.close(
            id,
            &[TaskState::Starting],
            ReportStatus::Failed,
            &text,
            true,
            now(),
        );
        if fits {
            assert!(reported(result));
            let task = task(&store, id);
            assert_eq!(task.state, TaskState::Failed);
            assert_eq!(task.report_status, Some(ReportStatus::Failed));
            assert_eq!(task.report.unwrap(), text);
        } else {
            assert!(matches!(
                result,
                Err(Error::Tasks(crate::ledger::tasks::Error::TextTooLarge {
                    column: "report",
                    ..
                }))
            ));
            assert_eq!(state(&store, id), TaskState::Starting);
        }
    }
}
