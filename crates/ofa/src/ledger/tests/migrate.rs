use super::*;
use rusqlite::Connection;

fn tables(path: &Path) -> Vec<String> {
    let connection = Connection::open(path).unwrap();
    let mut statement = connection
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap();
    statement
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(|name| name.unwrap())
        .collect()
}

#[test]
fn a_new_ledger_has_every_table_wal_and_the_current_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("state/ledger.sqlite3");
    drop(Store::open(&path).unwrap());
    let found = tables(&path);
    for table in [
        "autopilot_proposals",
        "autopilot_state",
        "cost_samples",
        "routine_fires",
        "run_meta",
        "scan_cursor",
        "timeline",
    ] {
        assert!(found.iter().any(|name| name == table), "{table}: {found:?}");
    }
    let connection = Connection::open(&path).unwrap();
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, SCHEMA_VERSION);
    let mode: String = connection
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .unwrap();
    assert_eq!(mode, "wal");
}

#[test]
fn reopening_keeps_entries_and_runs_no_step_twice() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    Store::open(&path)
        .unwrap()
        .append(&run("r1"), &entry(TimelineKind::Dispatched), None)
        .unwrap();
    let store = Store::open(&path).unwrap();
    assert_eq!(store.timeline(&query("r1")).unwrap().len(), 1);
}

#[test]
fn a_newer_schema_is_refused_for_reading_and_writing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    drop(Store::open(&path).unwrap());
    Connection::open(&path)
        .unwrap()
        .pragma_update(None, "user_version", SCHEMA_VERSION + 1)
        .unwrap();
    assert!(matches!(
        Store::open(&path),
        Err(Error::NewerSchema { found, known, .. })
            if found == SCHEMA_VERSION + 1 && known == SCHEMA_VERSION
    ));
    assert!(matches!(
        Store::open_read(&path),
        Err(Error::NewerSchema { .. })
    ));
}

#[test]
fn reading_a_missing_ledger_finds_nothing_and_creates_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    assert!(Store::open_read(&path).unwrap().is_none());
    assert!(read_timeline(&path, &query("r1")).unwrap().is_empty());
    assert!(!path.exists());
}

#[cfg(unix)]
#[test]
fn the_file_is_private_to_its_owner() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    drop(Store::open(&path).unwrap());
    let mode = std::fs::metadata(&path).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn reopening_migrated_ledger_is_idempotent_and_preserves_version() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    drop(Store::open(&path).unwrap());
    drop(Store::open(&path).unwrap());
    let connection = Connection::open(&path).unwrap();
    let version: i64 = connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .unwrap();
    assert_eq!(version, SCHEMA_VERSION);
}
