//! Finished runs are not kept past their budget period: a merged run goes
//! with its timeline and cost samples once nothing of it falls in a period
//! still open, when the ledger worker starts and when a period ends.
use super::*;
use crate::ledger::{CostSample, Cursor, Tokens};
use chrono::{DateTime, Duration, Utc};
use std::sync::{
    Arc,
    atomic::{AtomicI64, Ordering},
};

fn soon() -> DateTime<Utc> {
    Utc::now() + Duration::minutes(1)
}

fn approved_and_merged(store: &mut Store, name: &str) {
    dispatch(store, name);
    approve(store, name);
    merge(store, name);
}

fn spent(key: &str, run: &str) -> CostSample {
    CostSample {
        source: "claude",
        dedupe_key: key.into(),
        at: Utc::now(),
        model: "m".into(),
        cwd: None,
        host: None,
        repo: Some(repo()),
        run: Some(run.into()),
        tokens: Tokens::default(),
        cost_micro_usd: 1_000,
    }
}

fn dispatch(store: &mut Store, name: &str) {
    let meta = RunMeta {
        branch: Some(name.into()),
        company: Some("shop".into()),
        member_id: Some("ada".into()),
        ..RunMeta::default()
    };
    store
        .append(&run(name), &entry(TimelineKind::Dispatched), Some(&meta))
        .unwrap();
}

fn approve(store: &mut Store, name: &str) {
    for verdict in ["review", "approve"] {
        let verdict = NewEntry::now(
            TimelineKind::ReviewVerdict,
            actor::USER,
            serde_json::json!({ "verdict": verdict }),
        );
        store.append(&run(name), &verdict, None).unwrap();
    }
}

fn merge(store: &mut Store, name: &str) {
    store
        .append(&run(name), &entry(TimelineKind::Merged), None)
        .unwrap();
}

fn rows(store: &Store, table: &str, name: &str) -> i64 {
    store
        .connection
        .query_row(
            &format!("SELECT COUNT(*) FROM {table} WHERE run_id = ?1"),
            [name],
            |row| row.get(0),
        )
        .unwrap()
}

fn gone(store: &Store, name: &str) -> bool {
    ["run_meta", "timeline", "cost_samples"]
        .iter()
        .all(|table| rows(store, table, name) == 0)
}

#[test]
fn a_merged_run_stays_and_counts_toward_budgets_until_its_period_ends() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    approved_and_merged(&mut store, "r1");
    store.record_scan(&[spent("a", "r1")], &[]).unwrap();
    // Recording the merge deletes nothing.
    assert_eq!(
        store.meta(Some(repo()), "r1").unwrap().unwrap().review,
        ReviewState::Merged
    );
    let period = Utc::now() - Duration::days(1);
    assert_eq!(store.purge_finished_runs(period).unwrap(), 0);
    assert_eq!(
        store.company_cost("shop", period).unwrap().cost_micro_usd,
        1_000
    );
    assert_eq!(
        store.company_member_costs("shop", period).unwrap(),
        [("ada".to_owned(), 1_000)]
    );
    // Once the period holding it has ended, the run goes.
    assert_eq!(store.purge_finished_runs(soon()).unwrap(), 1);
    assert!(gone(&store, "r1"));
    assert_eq!(
        store.company_cost("shop", period).unwrap().cost_micro_usd,
        0
    );
}

#[test]
fn a_merged_run_with_spend_in_an_open_period_stays() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    approved_and_merged(&mut store, "r1");
    store.record_scan(&[spent("a", "r1")], &[]).unwrap();
    // Its metadata and entries are old, its newest sample is not.
    store
        .connection
        .execute_batch(
            "UPDATE run_meta SET updated_at = 0; UPDATE timeline SET at = 0; \
             UPDATE run_meta SET started_at = 0;",
        )
        .unwrap();
    let open = Utc::now() - Duration::hours(1);
    assert_eq!(store.purge_finished_runs(open).unwrap(), 0);
    store
        .connection
        .execute("UPDATE cost_samples SET at = 0", [])
        .unwrap();
    assert_eq!(store.purge_finished_runs(open).unwrap(), 1);
    assert!(gone(&store, "r1"));
}

#[test]
fn a_merge_nobody_approved_and_other_runs_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    dispatch(&mut store, "unapproved");
    merge(&mut store, "unapproved");
    dispatch(&mut store, "approved");
    approve(&mut store, "approved");
    approved_and_merged(&mut store, "task-7");
    store.record_scan(&[spent("a", "task-7")], &[]).unwrap();
    assert_eq!(store.purge_finished_runs(soon()).unwrap(), 0);
    for (name, state) in [
        ("unapproved", ReviewState::Running),
        ("approved", ReviewState::Approved),
        ("task-7", ReviewState::Merged),
    ] {
        assert_eq!(
            store.meta(Some(repo()), name).unwrap().unwrap().review,
            state,
            "{name}"
        );
    }
    assert_eq!(rows(&store, "cost_samples", "task-7"), 1);
}

#[test]
fn the_worker_purges_as_it_starts_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let mut store = Store::open(&path).unwrap();
    approved_and_merged(&mut store, "r1");
    dispatch(&mut store, "r2");
    approved_and_merged(&mut store, "task-3");
    let cursor = Cursor {
        offset: 1,
        ..Cursor::default()
    };
    store
        .record_scan(
            &[spent("a", "r1"), spent("b", "r2"), spent("c", "task-3")],
            &[("/t.jsonl".into(), cursor)],
        )
        .unwrap();
    drop(store);
    let bound = soon();
    let handle = LedgerHandle::start_with(path.clone(), move || bound).unwrap();
    assert!(handle.flush());
    drop(handle);
    let mut store = Store::open(&path).unwrap();
    assert!(gone(&store, "r1"));
    assert_eq!(store.purge_finished_runs(bound).unwrap(), 0);
    assert_eq!(rows(&store, "timeline", "r2"), 1);
    assert_eq!(rows(&store, "cost_samples", "r2"), 1);
    assert_eq!(rows(&store, "cost_samples", "task-3"), 1);
    assert_eq!(rows(&store, "run_meta", "task-3"), 1);
    assert_eq!(store.cursors().unwrap().len(), 1);
}

#[test]
fn the_worker_purges_again_on_the_first_write_after_a_period_ends() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let mut store = Store::open(&path).unwrap();
    approved_and_merged(&mut store, "r1");
    drop(store);
    let bound = Arc::new(AtomicI64::new(0));
    let read = Arc::clone(&bound);
    let handle = LedgerHandle::start_with(path.clone(), move || {
        DateTime::from_timestamp_millis(read.load(Ordering::SeqCst)).unwrap_or_default()
    })
    .unwrap();
    assert!(handle.flush());
    let store = Store::open(&path).unwrap();
    // Still in an open period.
    assert_eq!(rows(&store, "run_meta", "r1"), 1);
    bound.store(soon().timestamp_millis(), Ordering::SeqCst);
    handle.record(run("r2"), entry(TimelineKind::Prompted));
    assert!(handle.flush());
    assert!(gone(&store, "r1"));
    assert_eq!(rows(&store, "timeline", "r2"), 1);
}

/// Purges a merged run holding enough timeline to fill pages, and returns
/// the pages left free afterwards.
fn free_pages_after_purge(path: &Path) -> i64 {
    let mut store = Store::open(path).unwrap();
    dispatch(&mut store, "r1");
    let payload = serde_json::json!({ "text": "x".repeat(3000) });
    for _ in 0..200 {
        let note = NewEntry::now(TimelineKind::Prompted, actor::USER, payload.clone());
        store.append(&run("r1"), &note, None).unwrap();
    }
    approve(&mut store, "r1");
    merge(&mut store, "r1");
    assert_eq!(store.purge_finished_runs(soon()).unwrap(), 1);
    store
        .connection
        .query_row("PRAGMA freelist_count", [], |row| row.get(0))
        .unwrap()
}

#[test]
fn space_is_given_back_only_where_auto_vacuum_is_incremental() {
    let dir = tempfile::tempdir().unwrap();
    // The default: nothing is rewritten, the pages stay free for reuse.
    assert!(free_pages_after_purge(&dir.path().join("plain.sqlite3")) > 0);
    let incremental = dir.path().join("incremental.sqlite3");
    {
        let connection = rusqlite::Connection::open(&incremental).unwrap();
        connection
            .pragma_update(None, "auto_vacuum", "INCREMENTAL")
            .unwrap();
        // The mode is fixed when the first table is written.
        connection.execute_batch("CREATE TABLE seed (x)").unwrap();
    }
    assert_eq!(free_pages_after_purge(&incremental), 0);
}
