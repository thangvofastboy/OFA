#![allow(clippy::unwrap_used)]
use super::*;
use chrono::{DateTime, Utc};

mod classify;
mod kept_samples;
mod ledger;
mod listing;
mod offer_folder;
mod orphan;
mod still_idle;
mod still_task;

const HOST: &str = "unix:///var/run/docker.sock";

fn id(n: u8) -> String {
    format!("{n:02x}").repeat(32)
}

fn time(text: &str) -> DateTime<Utc> {
    text.parse().unwrap()
}

fn container(n: u8, name: &str) -> Inspected {
    Inspected {
        auto_remove: false,
        id: id(n),
        labels: Labels::default(),
        name: name.into(),
        network_mode: "bridge".into(),
        open_stdin: false,
        pid: 4242,
        restart_policy: "no".into(),
        started_at: time("2026-12-01T00:00:00Z"),
    }
}

fn in_project(mut container: Inspected, project: &str, dir: &str) -> Inspected {
    container.labels.project = Some(project.into());
    container.labels.working_dir = Some(dir.into());
    container
}

fn facts<'a>(policy: &'a RunningPolicy, tasks: &'a TaskWorktrees) -> Facts<'a> {
    Facts {
        home: None,
        now: time("2026-12-22T00:00:00Z"),
        policy,
        tasks,
    }
}

#[test]
fn the_running_listing_inspect_and_recheck_only_read() {
    let ids = [id(1), id(2)];
    let loose = units(&[container(1, "a"), container(2, "b")]);
    let project = units(&[in_project(container(3, "c"), "web", "/home/u/web")]);
    let allowed = [
        "container",
        "ls",
        "inspect",
        "--no-trunc",
        "--filter",
        "status=running",
        "status=restarting",
        "status=paused",
        "--format",
        LS_TEMPLATE,
        INSPECT_TEMPLATE,
    ];
    for args in [
        running_args(HOST),
        inspect_args(HOST, &ids),
        recheck_args(HOST, &loose[0]),
        recheck_args(HOST, &project[0]),
    ] {
        assert_eq!(args[..2], ["--host", HOST], "{args:?}");
        for word in &args[2..] {
            assert!(
                allowed.contains(&word.as_str())
                    || ids.contains(word)
                    || word.starts_with("label=")
                    || word.starts_with("id="),
                "{word} in {args:?}"
            );
        }
        for forbidden in [
            "stop", "kill", "rm", "start", "restart", "exec", "run", "prune", "pause", "update",
        ] {
            assert!(!args.iter().any(|word| word == forbidden), "{args:?}");
        }
    }
    assert_eq!(
        running_args(HOST)[2..],
        [
            "container",
            "ls",
            "--no-trunc",
            "--filter",
            "status=running",
            "--filter",
            "status=restarting",
            "--filter",
            "status=paused",
            "--format",
            LS_TEMPLATE
        ]
    );
}

#[test]
fn a_recheck_lists_the_project_by_its_labels_and_a_loose_container_by_id() {
    let project = units(&[in_project(container(3, "c"), "web", "/home/u/web")]);
    let args = recheck_args(HOST, &project[0]);
    let filters: Vec<&str> = args
        .windows(2)
        .filter(|pair| pair[0] == "--filter")
        .map(|pair| pair[1].as_str())
        .collect();
    assert_eq!(
        filters,
        [
            "label=com.docker.compose.project=web",
            "label=com.docker.compose.project.working_dir=/home/u/web",
            "status=running",
            "status=restarting",
            "status=paused",
        ]
    );
    let loose = units(&[container(1, "a")]);
    let args = recheck_args(HOST, &loose[0]);
    assert!(args.contains(&format!("id={}", id(1))), "{args:?}");
    assert!(
        !args.iter().any(|word| word.starts_with("label=")),
        "{args:?}"
    );
}

#[test]
fn an_inspect_asks_for_at_most_one_batch_of_ids() {
    let ids: Vec<String> = (0..150).map(|n| id((n % 250) as u8)).collect();
    let args = inspect_args(HOST, &ids);
    assert_eq!(args.len(), 2 + 4 + INSPECT_BATCH);
    assert_eq!(
        args[2..6],
        ["container", "inspect", "--format", INSPECT_TEMPLATE]
    );
}

#[test]
fn units_group_by_project_and_folder_in_listing_order() {
    let found = units(&[
        in_project(container(1, "web-db-1"), "web", "/w/web"),
        container(2, "loose"),
        in_project(container(3, "web-app-1"), "web", "/w/web"),
        in_project(container(4, "web-db-1"), "web", "/w/other"),
    ]);
    let shape: Vec<(Option<&str>, Option<&str>, Vec<&str>)> = found
        .iter()
        .map(|unit| {
            (
                unit.project.as_deref(),
                unit.working_dir.as_deref(),
                unit.containers.iter().map(|c| c.name.as_str()).collect(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        [
            (Some("web"), Some("/w/web"), vec!["web-db-1", "web-app-1"]),
            (None, None, vec!["loose"]),
            (Some("web"), Some("/w/other"), vec!["web-db-1"]),
        ]
    );
}

#[test]
fn every_exclusion_hides_the_whole_unit() {
    let policy = RunningPolicy {
        keep: vec!["portainer".into(), "keepme".into()],
        ..RunningPolicy::default()
    };
    let tasks = TaskWorktrees::default();
    let facts = facts(&policy, &tasks);
    let old = |n, name| {
        let mut c = container(n, name);
        c.started_at = time("2026-01-01T00:00:00Z");
        c
    };
    // Old enough for (c) on its own.
    assert_eq!(
        assess(&units(&[old(1, "db")])[0], &facts, |_| true),
        [Why::Idle, Why::LongRunning]
    );
    let excluded: [fn(&mut Inspected); 5] = [
        |c| c.auto_remove = true,
        |c| c.labels.testcontainers = true,
        |c| c.labels.keep = true,
        |c| c.labels.swarm = true,
        |c| c.name = "portainer".into(),
    ];
    for exclude in excluded {
        let mut member = old(2, "db-2");
        exclude(&mut member);
        let unit = units(&[
            in_project(old(1, "db-1"), "p", "/w/p"),
            in_project(member, "p", "/w/p"),
        ]);
        assert_eq!(unit.len(), 1, "{unit:?}");
        assert_eq!(
            assess(&unit[0], &facts, |_| true),
            Vec::<Why>::new(),
            "{unit:?}"
        );
    }
    // A keep-listed project name keeps the whole project up.
    let unit = units(&[
        in_project(old(1, "db-1"), "keepme", "/w/k"),
        in_project(old(2, "db-2"), "keepme", "/w/k"),
    ]);
    assert_eq!(unit.len(), 1, "{unit:?}");
    assert_eq!(assess(&unit[0], &facts, |_| true), Vec::<Why>::new());
}

#[test]
fn stdin_and_restart_policies_hide_only_idle_and_long_running() {
    let policy = RunningPolicy::default();
    let tasks = TaskWorktrees {
        active: Vec::new(),
        terminal: vec!["/w/task".into()],
    };
    let facts = facts(&policy, &tasks);
    let quiet: [fn(&mut Inspected); 3] = [
        |c| c.open_stdin = true,
        |c| c.restart_policy = "always".into(),
        |c| c.restart_policy = "unless-stopped".into(),
    ];
    for exclude in quiet {
        let mut member = container(2, "b");
        exclude(&mut member);
        let unit = &units(&[
            in_project(container(1, "a"), "p", "/w/task/app"),
            in_project(member, "p", "/w/task/app"),
        ])[0];
        assert_eq!(assess(unit, &facts, |_| true), [Why::TaskEnded]);
    }
    let mut other = container(3, "c");
    other.restart_policy = "on-failure".into();
    assert_eq!(
        assess(&units(&[other])[0], &facts, |_| true),
        [Why::Idle, Why::LongRunning]
    );
}

#[test]
fn idle_needs_every_container_and_long_running_the_youngest() {
    let policy = RunningPolicy::default();
    let tasks = TaskWorktrees::default();
    let facts = facts(&policy, &tasks);
    let mut young = in_project(container(2, "b"), "p", "/w/p");
    young.started_at = time("2026-12-21T00:00:00Z");
    let unit = &units(&[in_project(container(1, "a"), "p", "/w/p"), young])[0];
    assert_eq!(assess(unit, &facts, |c| c.name == "a"), Vec::<Why>::new());
    assert_eq!(assess(unit, &facts, |_| true), [Why::Idle]);
    // 14 days to the second is enough; a second less is not.
    let mut exact = container(3, "c");
    exact.started_at = time("2026-12-08T00:00:00Z");
    assert!(long_running(&units(&[exact.clone()])[0], facts.now, 14));
    exact.started_at = time("2026-12-08T00:00:01Z");
    assert!(!long_running(&units(&[exact.clone()])[0], facts.now, 14));
    // A start in the future, or a limit of 0, never counts.
    exact.started_at = time("2027-01-01T00:00:00Z");
    assert!(!long_running(&units(&[exact.clone()])[0], facts.now, 14));
    assert!(!long_running(&units(&[container(4, "d")])[0], facts.now, 0));
}

#[cfg(unix)]
#[test]
fn reasons_come_in_the_table_order() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    let gone = home.join("task/gone");
    std::fs::create_dir(home.join("task")).unwrap();
    let policy = RunningPolicy::default();
    let tasks = TaskWorktrees {
        active: Vec::new(),
        terminal: vec![home.join("task")],
    };
    let mut facts = facts(&policy, &tasks);
    facts.home = Some(&home);
    let unit = &units(&[in_project(container(1, "a"), "p", gone.to_str().unwrap())])[0];
    assert_eq!(
        assess(unit, &facts, |_| true),
        [
            Why::Orphaned {
                in_work_tree: false
            },
            Why::TaskEnded,
            Why::Idle,
            Why::LongRunning
        ]
    );
}

#[test]
fn inside_compares_whole_components_and_refuses_dot_dot() {
    let tasks = TaskWorktrees {
        active: Vec::new(),
        terminal: vec!["/w/app".into()],
    };
    assert!(tasks.ended(Path::new("/w/app")));
    assert!(tasks.ended(Path::new("/w/app/sub")));
    assert!(!tasks.ended(Path::new("/w/app-2")));
    assert_eq!(normalise(Path::new("/w/./app/")), Some("/w/app".into()));
    assert_eq!(normalise(Path::new("/w/x/../app")), None);
    assert_eq!(normalise(Path::new("w/app")), None);
}

#[test]
fn an_active_task_on_the_same_worktree_wins() {
    let tasks = TaskWorktrees {
        active: vec!["/w/app".into()],
        terminal: vec!["/w/app".into(), "/w/old".into()],
    };
    assert!(!tasks.ended(Path::new("/w/app/sub")));
    assert!(tasks.ended(Path::new("/w/old")));
    assert!(!TaskWorktrees::default().ended(Path::new("/w/old")));
}
