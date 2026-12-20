use super::*;
use crate::ledger::{CostFilter, CostSample, Cursor, Tokens};
use chrono::{Duration, Utc};

fn days_ago(days: i64) -> i64 {
    (Utc::now() - Duration::days(days)).timestamp_millis()
}

/// A sample as a ledger written before retention existed holds it.
fn insert_keyed(store: &Store, key: &str, model: &str, at: i64, input: i64, cost: i64) {
    store
        .connection
        .execute(
            "INSERT INTO cost_samples (repo_uuid, run_id, at, model, input_tokens, \
             cost_micro_usd, source, cwd, dedupe_key, host) \
             VALUES ('', '', ?1, ?2, ?3, ?4, 'claude', '/wt/a', ?5, NULL)",
            rusqlite::params![at, model, input, cost, key],
        )
        .unwrap();
}

fn rows(store: &Store, sql: &str) -> i64 {
    store
        .connection
        .query_row(sql, [], |row| row.get(0))
        .unwrap()
}

fn sample(key: &str, at: chrono::DateTime<Utc>) -> CostSample {
    CostSample {
        source: "claude",
        dedupe_key: key.into(),
        at,
        model: "m".into(),
        cwd: Some("/wt/a".into()),
        host: None,
        repo: None,
        run: None,
        tokens: Tokens {
            input: 5,
            ..Default::default()
        },
        cost_micro_usd: 50,
    }
}

#[test]
fn old_samples_roll_up_by_day_and_every_total_stays_the_same() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let day = days_ago(500);
    insert_keyed(&store, "old1", "m", day, 1, 10);
    insert_keyed(&store, "old2", "m", day + 1, 2, 20);
    insert_keyed(&store, "old3", "other", day + 2, 4, 40);
    insert_keyed(&store, "recent", "m", days_ago(1), 8, 80);
    let all = CostFilter::default();
    let before = store.cost_totals(&all).unwrap();
    let by_model = store.cost_by_model(&all, 10).unwrap();
    assert_eq!(before.samples, 4);

    assert_eq!(store.record_scan(&[], &[]).unwrap(), 0);
    assert_eq!(store.cost_totals(&all).unwrap(), before);
    assert_eq!(store.cost_by_model(&all, 10).unwrap(), by_model);
    assert_eq!(rows(&store, "SELECT COUNT(*) FROM cost_samples"), 3);
    assert_eq!(
        rows(
            &store,
            "SELECT COUNT(*) FROM cost_samples WHERE dedupe_key IS NOT NULL"
        ),
        1
    );
    // The unattributed directory survives, so a later dispatch can claim it.
    assert_eq!(store.unattributed_cwds(None, 10).unwrap(), ["/wt/a"]);

    // A rolled-up response read again is not counted a second time.
    let again = sample("old1", Utc::now() - Duration::days(500));
    assert_eq!(store.record_scan(&[again], &[]).unwrap(), 0);
    assert_eq!(store.cost_totals(&all).unwrap(), before);
}

#[test]
fn cursors_of_gone_or_long_idle_transcripts_are_dropped() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    let present = dir.path().join("present.jsonl");
    std::fs::write(&present, "").unwrap();
    let present = present.to_string_lossy().into_owned();
    let gone = dir.path().join("gone.jsonl").to_string_lossy().into_owned();
    for (path, idle) in [
        (present.as_str(), 60),
        (gone.as_str(), 60),
        ("ssh:box:/home/u/.claude/a.jsonl", 500),
        ("ssh:box:/home/u/.claude/b.jsonl", 60),
    ] {
        store
            .connection
            .execute(
                "INSERT INTO scan_cursor (path, offset, modified_at, updated_at) \
                 VALUES (?1, 1, NULL, ?2)",
                rusqlite::params![path, days_ago(idle)],
            )
            .unwrap();
    }
    let fresh = dir
        .path()
        .join("fresh.jsonl")
        .to_string_lossy()
        .into_owned();
    store
        .record_scan(&[], &[(fresh.clone(), Cursor::default())])
        .unwrap();
    let mut kept: Vec<String> = store.cursors().unwrap().into_keys().collect();
    kept.sort();
    let mut wanted = vec![fresh, present, "ssh:box:/home/u/.claude/b.jsonl".to_owned()];
    wanted.sort();
    assert_eq!(kept, wanted);
}
