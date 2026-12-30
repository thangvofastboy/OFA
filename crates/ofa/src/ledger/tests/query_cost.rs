use super::*;
use chrono::{Duration, Utc};
use rusqlite::Connection;

fn member_meta() -> RunMeta {
    RunMeta {
        branch: Some("a".into()),
        company: Some("shop".into()),
        member_id: Some("ada".into()),
        ..RunMeta::default()
    }
}

/// The steps SQLite's planner takes for `sql`.
fn plan(store: &Store, sql: &str) -> Vec<String> {
    store
        .connection
        .prepare(&format!("EXPLAIN QUERY PLAN {sql}"))
        .unwrap()
        .query_map([], |row| row.get::<_, String>(3))
        .unwrap()
        .map(|step| step.unwrap())
        .collect()
}

fn uses(store: &Store, sql: &str, index: &str) {
    let steps = plan(store, sql);
    assert!(
        steps.iter().any(|step| step.contains(index)),
        "{sql}: {steps:?}"
    );
}

fn timeline_rows(store: &Store, run: &str) -> i64 {
    store
        .connection
        .query_row(
            "SELECT COUNT(*) FROM timeline WHERE run_id = ?1",
            [run],
            |row| row.get(0),
        )
        .unwrap()
}

#[test]
fn a_run_holds_a_little_past_its_cap_before_it_is_pruned_back() {
    let (_dir, mut store) = open_store();
    for _ in 0..timeline::KEEP_PER_RUN + 3 {
        store
            .append(&run("r1"), &entry(TimelineKind::Prompted), None)
            .unwrap();
    }
    // Pruning walks the newest entries, so it waits for some slack.
    assert_eq!(
        timeline_rows(&store, "r1"),
        (timeline::KEEP_PER_RUN + 3) as i64
    );
    for _ in timeline::KEEP_PER_RUN + 3..=timeline::KEEP_PER_RUN + timeline::PRUNE_SLACK {
        store
            .append(&run("r1"), &entry(TimelineKind::Prompted), None)
            .unwrap();
    }
    assert_eq!(timeline_rows(&store, "r1"), timeline::KEEP_PER_RUN as i64);
}

#[test]
fn a_runs_start_outlives_its_pruned_first_entries() {
    let (_dir, mut store) = open_store();
    let dispatched = Utc::now() - Duration::days(1);
    let mut first = entry(TimelineKind::Dispatched);
    first.at = dispatched;
    store
        .append(&run("r1"), &first, Some(&member_meta()))
        .unwrap();
    for _ in 0..timeline::KEEP_PER_RUN + timeline::PRUNE_SLACK + 1 {
        store
            .append(&run("r1"), &entry(TimelineKind::Prompted), None)
            .unwrap();
    }
    let dispatches: i64 = store
        .connection
        .query_row(
            "SELECT COUNT(*) FROM timeline WHERE kind = ?1",
            [TimelineKind::Dispatched.as_str()],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(dispatches, 0);
    let open = store
        .company_open_runs("shop", Utc::now() - Duration::days(7))
        .unwrap();
    let [open] = open.as_slice() else {
        panic!("expected one open run: {open:?}");
    };
    assert_eq!(
        open.started.map(|started| started.timestamp_millis()),
        Some(dispatched.timestamp_millis())
    );
}

#[test]
fn a_run_saved_after_its_entries_starts_at_its_oldest_one() {
    let (_dir, mut store) = open_store();
    let dispatched = Utc::now() - Duration::hours(3);
    let mut first = entry(TimelineKind::Dispatched);
    first.at = dispatched;
    store.append(&run("r1"), &first, None).unwrap();
    store.save_meta(repo(), "r1", &member_meta()).unwrap();
    let open = store
        .company_open_runs("shop", Utc::now() - Duration::days(7))
        .unwrap();
    assert_eq!(
        open[0].started.map(|started| started.timestamp_millis()),
        Some(dispatched.timestamp_millis())
    );
}

#[test]
fn a_version_nine_ledger_gains_run_starts_and_keeps_its_rows() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let repo_text = repo().hyphenated().to_string();
    {
        let connection = Connection::open(&path).unwrap();
        for step in &crate::ledger::migrate::STEPS[..9] {
            connection.execute_batch(step).unwrap();
        }
        connection.pragma_update(None, "user_version", 9).unwrap();
        for run in ["r1", "r2"] {
            connection
                .execute(
                    "INSERT INTO run_meta (repo_uuid, run_id, branch, updated_at) \
                     VALUES (?1, ?2, 'b', 300)",
                    rusqlite::params![repo_text, run],
                )
                .unwrap();
        }
        for at in [200, 100, 300] {
            connection
                .execute(
                    "INSERT INTO timeline (repo_uuid, run_id, at, kind, actor, payload_json) \
                     VALUES (?1, 'r1', ?2, 'prompted', 'user', '{}')",
                    rusqlite::params![repo_text, at],
                )
                .unwrap();
        }
    }
    let store = Store::open(&path).unwrap();
    let started = |store: &Store, run: &str| -> Option<i64> {
        store
            .connection
            .query_row(
                "SELECT started_at FROM run_meta WHERE run_id = ?1",
                [run],
                |row| row.get(0),
            )
            .unwrap()
    };
    assert_eq!(started(&store, "r1"), Some(100));
    // No entries: unknown, as before.
    assert_eq!(started(&store, "r2"), None);
    assert_eq!(timeline_rows(&store, "r1"), 3);
    let meta = store.meta(Some(repo()), "r1").unwrap().unwrap();
    assert_eq!(meta.meta.branch.as_deref(), Some("b"));
    drop(store);
    // Running the steps again changes nothing.
    let store = Store::open(&path).unwrap();
    assert_eq!(started(&store, "r1"), Some(100));
}

#[test]
fn run_lookups_use_their_indexes() {
    let (_dir, store) = open_store();
    // A merge since a time, as the activity chart counts them.
    uses(
        &store,
        "SELECT 1 FROM timeline t WHERE t.repo_uuid = 'a' AND t.run_id = 'b' \
         AND t.kind = 'merged' AND t.at >= 0",
        "timeline_run_at_idx",
    );
    // A run's latest activity, as remote hosts are ranked.
    uses(
        &store,
        "SELECT MAX(t.at) FROM timeline t WHERE t.repo_uuid = 'a' AND t.run_id = 'b'",
        "timeline_run_at_idx",
    );
    // A run's metadata without its repository.
    uses(
        &store,
        "SELECT branch FROM run_meta WHERE run_id = 'b' ORDER BY updated_at DESC LIMIT 1",
        "run_meta_run_idx",
    );
}

fn open_store() -> (tempfile::TempDir, Store) {
    let dir = tempfile::tempdir().unwrap();
    let store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    (dir, store)
}

#[test]
fn cost_filters_name_only_what_they_set_so_indexes_serve_them() {
    let (_dir, store) = open_store();
    let run_filter = CostFilter {
        repo: Some(repo()),
        run: Some("r1".into()),
        ..CostFilter::default()
    };
    let sql = crate::ledger::cost::FilterSql::new(&run_filter);
    assert_eq!(sql.clause, "repo_uuid = ?1 AND run_id = ?2");
    assert_eq!(sql.values.len(), 2);
    let explain = |sql: &crate::ledger::cost::FilterSql| -> Vec<String> {
        store
            .connection
            .prepare(&format!(
                "EXPLAIN QUERY PLAN SELECT 1 FROM cost_samples WHERE {}",
                sql.clause
            ))
            .unwrap()
            .query_map(rusqlite::params_from_iter(&sql.values), |row| {
                row.get::<_, String>(3)
            })
            .unwrap()
            .map(|step| step.unwrap())
            .collect()
    };
    let steps = explain(&sql);
    assert!(
        steps
            .iter()
            .any(|step| step.contains("cost_samples_run_idx")),
        "{steps:?}"
    );
    let local = crate::ledger::cost::FilterSql::new(&CostFilter {
        host: Some(HostScope::Local),
        since: Some(Utc::now()),
        ..CostFilter::default()
    });
    assert_eq!(local.clause, "at >= ?1 AND host IS NULL");
    let remote = crate::ledger::cost::FilterSql::new(&CostFilter {
        host: Some(HostScope::Remote("me@box".into())),
        ..CostFilter::default()
    });
    assert_eq!(remote.clause, "host = ?1");
    let none = crate::ledger::cost::FilterSql::new(&CostFilter::default());
    assert_eq!(none.clause, "1");
    assert!(none.values.is_empty());
}

#[test]
fn local_worktree_runs_are_the_newest_local_ones_with_their_metadata() {
    let (_dir, mut store) = open_store();
    let worktree = |run: &str, host: Option<&str>| RunMeta {
        company: Some("shop".into()),
        member_id: Some(format!("{run}-member")),
        worktree: Some(format!("/work/{run}")),
        host: host.map(str::to_owned),
        ..RunMeta::default()
    };
    for (run, host) in [
        ("old", None),
        ("remote", Some("me@box")),
        ("mid", None),
        ("new", None),
    ] {
        store.save_meta(repo(), run, &worktree(run, host)).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    store.save_meta(repo(), "bare", &member_meta()).unwrap();
    let runs = store.local_worktree_runs(2).unwrap();
    let names: Vec<_> = runs.iter().map(|(run, _)| run.as_str()).collect();
    assert_eq!(names, ["new", "mid"]);
    let (_, stored) = &runs[0];
    assert_eq!(stored.repo, repo());
    assert_eq!(stored.meta.company.as_deref(), Some("shop"));
    assert_eq!(stored.meta.member_id.as_deref(), Some("new-member"));
    assert_eq!(stored.meta.worktree.as_deref(), Some("/work/new"));
}

#[test]
fn an_idle_cursor_this_scan_moved_is_kept_though_its_file_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let gone = dir.path().join("gone.jsonl").to_string_lossy().into_owned();
    let moved = dir
        .path()
        .join("moved.jsonl")
        .to_string_lossy()
        .into_owned();
    for path in [&gone, &moved] {
        store
            .connection
            .execute(
                "INSERT INTO scan_cursor (path, offset, modified_at, updated_at) \
                 VALUES (?1, 1, NULL, ?2)",
                rusqlite::params![path, (Utc::now() - Duration::days(60)).timestamp_millis()],
            )
            .unwrap();
    }
    store
        .record_scan(&[], &[(moved.clone(), Cursor::default())])
        .unwrap();
    let kept: Vec<String> = store.cursors().unwrap().into_keys().collect();
    assert_eq!(kept, [moved]);
}
