//! Claude profiles: a tree's allowed list, the profile a task asks for and
//! the one its agent runs under (schema step 9).
use super::*;
use crate::ledger::tasks::MAX_PROFILES;

fn listed(names: &[&str]) -> Limits {
    Limits {
        allowed_profiles: names.iter().map(|&name| name.to_owned()).collect(),
        ..limits(3, 12, 2)
    }
}

fn asking(profile: Option<&str>) -> NewTask {
    NewTask {
        profile: profile.map(str::to_owned),
        ..new_task("claude")
    }
}

fn child_asking(store: &mut Store, parent: i64, profile: Option<&str>) -> Placed {
    store
        .insert_child(parent, &asking(profile), None, now())
        .unwrap()
}

fn bad_profile(error: &Error) -> bool {
    matches!(
        tasks_error(error),
        crate::ledger::tasks::Error::BadProfile { .. }
    )
}

#[test]
fn migrating_from_version_8_keeps_the_trees_and_allows_any_profile() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    // The schema before step 9; fixed, since steps only append.
    let previous = 8_i64;
    {
        let connection = Connection::open(&path).unwrap();
        for step in &crate::ledger::migrate::STEPS[..previous as usize] {
            connection.execute_batch(step).unwrap();
        }
        connection
            .pragma_update(None, "user_version", previous)
            .unwrap();
        connection
            .execute_batch(
                "INSERT INTO tasks (id, root_id, parent_id, repo, title, prompt, kind, state, \
                 depth, created_at, started_at, updated_at, base) VALUES \
                 (1, 1, NULL, '/work/app', 'Ship it', 'Ship it', 'claude', 'running', 0, \
                  1, 1, 1, 'abc'); \
                 INSERT INTO task_limits (root_id, max_running, max_total, max_depth, \
                 allowed_kinds, budget_micro_usd, company, paused) \
                 VALUES (1, 3, 12, 2, '[\"claude\"]', NULL, 'acme', 0);",
            )
            .unwrap();
    }
    let mut store = Store::open(&path).unwrap();
    assert_eq!(count(&store, "PRAGMA user_version"), SCHEMA_VERSION);
    let root = task(&store, 1);
    assert_eq!(
        (root.profile, root.launch_profile, root.base.as_deref()),
        (None, None, Some("abc"))
    );
    let limits = store.limits(1).unwrap().unwrap();
    assert!(limits.allowed_profiles.is_empty());
    assert_eq!(limits.allowed_kinds, ["claude"]);
    // An empty list allows any profile, as before the step.
    let placed = child_asking(&mut store, 1, Some("work"));
    assert_eq!((placed.state, placed.reason), (TaskState::Starting, None));
    assert_eq!(task(&store, placed.id).profile.as_deref(), Some("work"));
}

#[test]
fn placement_holds_an_asked_profile_to_a_listed_tree() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let any = running_root(&mut store, &limits(9, 12, 2));
    for profile in [None, Some("work"), Some("spare")] {
        let placed = child_asking(&mut store, any, profile);
        assert_eq!(placed.state, TaskState::Starting, "{profile:?}");
    }

    let tree = running_root(&mut store, &listed(&["work", "alt"]));
    // Picked for it: the launch keeps the pick inside the list.
    assert_eq!(
        child_asking(&mut store, tree, None).state,
        TaskState::Starting
    );
    assert_eq!(
        child_asking(&mut store, tree, Some("alt")).state,
        TaskState::Starting
    );
    // Names compare exactly: claude-swap names are files.
    for outside in ["spare", "Work"] {
        let placed = child_asking(&mut store, tree, Some(outside));
        assert_eq!(
            (placed.state, placed.reason),
            (TaskState::AwaitingApproval, Some(Reason::ProfileNotAllowed)),
            "{outside}"
        );
        assert_eq!(task(&store, placed.id).profile.as_deref(), Some(outside));
    }
}

#[test]
fn approval_sets_keeps_or_clears_the_asked_profile() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let tree = running_root(&mut store, &listed(&["work"]));
    let kept = child_asking(&mut store, tree, Some("spare")).id;
    let set = child_asking(&mut store, tree, Some("spare")).id;
    let cleared = child_asking(&mut store, tree, Some("spare")).id;
    for (id, change, wanted) in [
        (kept, ProfileChange::Keep, Some("spare")),
        (set, ProfileChange::Set(Some("alt".into())), Some("alt")),
        (cleared, ProfileChange::Set(None), None),
    ] {
        let placed = store.approve_waiting(id, &change, now()).unwrap().unwrap();
        // Approval lifts the list, as it lifts kinds.
        assert_eq!(placed.state, TaskState::Starting, "{change:?}");
        assert_eq!(task(&store, id).profile.as_deref(), wanted, "{change:?}");
    }
    let waiting = child_asking(&mut store, tree, Some("spare")).id;
    let refused = store
        .approve_waiting(waiting, &ProfileChange::Set(Some("../x".into())), now())
        .unwrap_err();
    assert!(bad_profile(&refused), "{refused:?}");
    assert_eq!(state(&store, waiting), TaskState::AwaitingApproval);
}

#[test]
fn only_names_claude_swap_could_list_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(3, 12, 2));
    let long = "a".repeat(65);
    for name in ["../x", "-x", ".x", "a b", "", long.as_str()] {
        let error = store
            .insert_child(root, &asking(Some(name)), None, now())
            .unwrap_err();
        assert!(bad_profile(&error), "{name:?}: {error:?}");
        let error = store
            .insert_root(&asking(Some(name)), &limits(3, 12, 2), None, now())
            .unwrap_err();
        assert!(bad_profile(&error), "{name:?}: {error:?}");
        let error = store
            .insert_root(&new_task("claude"), &listed(&[name]), None, now())
            .unwrap_err();
        assert!(bad_profile(&error), "{name:?}: {error:?}");
        let launch = Launch {
            profile: Some(name.to_owned()),
            ..Launch::default()
        };
        let error = store.set_launch(root, &launch, now()).unwrap_err();
        assert!(bad_profile(&error), "{name:?}: {error:?}");
    }
    let fits = "a".repeat(64);
    assert!(
        store
            .insert_child(root, &asking(Some(fits.as_str())), None, now())
            .is_ok()
    );
    let many: Vec<String> = (0..=MAX_PROFILES).map(|n| format!("p{n}")).collect();
    let too_many = Limits {
        allowed_profiles: many,
        ..limits(3, 12, 2)
    };
    let error = store
        .insert_root(&new_task("claude"), &too_many, None, now())
        .unwrap_err();
    assert!(
        matches!(
            tasks_error(&error),
            crate::ledger::tasks::Error::TooManyProfiles { .. }
        ),
        "{error:?}"
    );
}

#[test]
fn a_launch_records_the_profile_its_agent_runs_under() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(3, 12, 2));
    let id = child_asking(&mut store, root, None).id;
    let launch = Launch {
        profile: Some("work".into()),
        ..Launch::default()
    };
    assert!(store.set_launch(id, &launch, now()).unwrap());
    // A later partial update keeps it.
    let pane = Launch {
        pane: Some("p2".into()),
        ..Launch::default()
    };
    assert!(store.set_launch(id, &pane, now()).unwrap());
    let launched = task(&store, id);
    assert_eq!(
        (launched.profile, launched.launch_profile.as_deref()),
        (None, Some("work"))
    );
}

#[test]
fn profiles_in_use_lists_only_starting_and_running_agents() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(9, 12, 2));
    let launch = |profile: &str| Launch {
        profile: Some(profile.into()),
        ..Launch::default()
    };
    assert!(store.set_launch(root, &launch("work"), now()).unwrap());
    let starting = child_asking(&mut store, root, None).id;
    assert!(store.set_launch(starting, &launch("alt"), now()).unwrap());
    let running = child_asking(&mut store, root, None).id;
    assert!(store.set_launch(running, &launch("work"), now()).unwrap());
    assert!(move_to(
        &mut store,
        running,
        TaskState::Starting,
        TaskState::Running
    ));
    let ended = child_asking(&mut store, root, None).id;
    assert!(store.set_launch(ended, &launch("spare"), now()).unwrap());
    assert!(
        store
            .transition(
                ended,
                &[TaskState::Starting],
                TaskState::Cancelled,
                ReasonChange::Keep,
                now()
            )
            .unwrap()
    );
    // Picked for it, not launched yet: holds nothing.
    child_asking(&mut store, root, None);
    assert_eq!(store.profiles_in_use().unwrap(), ["alt", "work"]);
}

#[test]
fn set_profile_rewrites_only_a_running_task() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let root = running_root(&mut store, &limits(3, 12, 2));
    let pane = Launch {
        terminal: Some("term1".into()),
        profile: Some("work".into()),
        ..Launch::default()
    };
    assert!(store.set_launch(root, &pane, now()).unwrap());
    assert!(
        store
            .set_profile(root, Some("alt"), "alt", Some("term9"), now())
            .unwrap()
    );
    let switched = task(&store, root);
    assert_eq!(
        (
            switched.profile.as_deref(),
            switched.launch_profile.as_deref(),
            switched.terminal.as_deref()
        ),
        (Some("alt"), Some("alt"), Some("term9"))
    );
    // `None` keeps the terminal; an auto pick clears the asked name.
    assert!(store.set_profile(root, None, "work", None, now()).unwrap());
    let switched = task(&store, root);
    assert_eq!(
        (switched.profile, switched.terminal.as_deref()),
        (None, Some("term9"))
    );
    assert!(store.set_profile(root, None, "../x", None, now()).is_err());

    let starting = child_asking(&mut store, root, None).id;
    assert!(
        !store
            .set_profile(starting, None, "alt", None, now())
            .unwrap()
    );
    assert!(
        store
            .transition(
                root,
                &[TaskState::Running],
                TaskState::Cancelled,
                ReasonChange::Keep,
                now()
            )
            .unwrap()
    );
    assert!(!store.set_profile(root, None, "alt", None, now()).unwrap());
    assert_eq!(task(&store, root).launch_profile.as_deref(), Some("work"));
}

#[test]
fn set_limits_keeps_the_profile_list_and_fails_closed_on_an_older_edit() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = open(&dir);
    let shown = listed(&["work", "alt"]);
    let root = running_root(&mut store, &shown);
    assert_eq!(store.limits(root).unwrap(), Some(shown.clone()));
    let narrowed = listed(&["work"]);
    assert!(store.set_limits(root, &shown, &narrowed, now()).unwrap());
    assert_eq!(store.limits(root).unwrap(), Some(narrowed.clone()));
    // An edit made without the list sees none, which no longer matches:
    // it is refused rather than widening the tree to any profile.
    let unlisted = limits(5, 12, 2);
    assert!(
        !store
            .set_limits(root, &limits(3, 12, 2), &unlisted, now())
            .unwrap()
    );
    assert_eq!(store.limits(root).unwrap(), Some(narrowed.clone()));
    let bad = listed(&["../x"]);
    let error = store.set_limits(root, &narrowed, &bad, now()).unwrap_err();
    assert!(bad_profile(&error), "{error:?}");
    let any = listed(&[]);
    assert!(store.set_limits(root, &narrowed, &any, now()).unwrap());
    assert!(
        store
            .limits(root)
            .unwrap()
            .unwrap()
            .allowed_profiles
            .is_empty()
    );
}

#[test]
fn widening_the_profile_list_is_a_raise() {
    // (old list, new list, raises)
    let cases: &[(&[&str], &[&str], bool)] = &[
        (&[], &[], false),
        (&["work"], &["work"], false),
        // Some to none: empty allows any.
        (&["work"], &[], true),
        // None to some narrows.
        (&[], &["work"], false),
        (&["work"], &["work", "alt"], true),
        (&["work", "alt"], &["work"], false),
        (&["work"], &["alt"], true),
    ];
    for &(old, new, raises) in cases {
        assert_eq!(
            listed(new).raises(&listed(old)),
            raises,
            "{old:?} -> {new:?}"
        );
        assert!(!listed(new).adds_kind(&listed(old)));
    }
}
