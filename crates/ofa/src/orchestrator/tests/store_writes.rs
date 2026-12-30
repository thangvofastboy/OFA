use super::*;
use rusqlite::Connection;
use std::time::{Duration, Instant};

fn database(dir: &tempfile::TempDir) -> std::path::PathBuf {
    dir.path()
        .join("repositories")
        .join("id")
        .join("state.sqlite3")
}

#[test]
fn reopening_a_current_database_waits_for_no_writer() {
    let dir = tempfile::tempdir().unwrap();
    let path = database(&dir);
    drop(Store::open(&path).unwrap());
    // agent-launcher in the middle of a write.
    let writer = Connection::open(&path).unwrap();
    writer.execute_batch("BEGIN IMMEDIATE").unwrap();
    let started = Instant::now();
    let reopened = Store::open(&path);
    let waited = started.elapsed();
    writer.execute_batch("ROLLBACK").unwrap();
    assert_eq!(reopened.unwrap().access(), Access::ReadWrite);
    assert!(waited < Duration::from_secs(2), "{waited:?}");
}

#[test]
fn an_unchanged_full_listing_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = database(&dir);
    let mut store = Store::open(&path).unwrap();
    let listing = [item(&github(), "1", "One"), item(&github(), "2", "Two")];
    let checkpoint = Checkpoint {
        last_full_at: Some(at("2026-10-09T02:24:37Z")),
        ..Checkpoint::default()
    };
    store
        .replace_items(&github(), &listing, &checkpoint)
        .unwrap();
    let watcher = Store::open(&path).unwrap();
    let before = watcher.data_version().unwrap();

    store
        .replace_items(&github(), &listing, &checkpoint)
        .unwrap();
    assert_eq!(watcher.data_version().unwrap(), before);

    // A new checkpoint alone is written.
    let later = Checkpoint {
        last_full_at: Some(at("2026-10-10T02:24:37Z")),
        ..Checkpoint::default()
    };
    store.replace_items(&github(), &listing, &later).unwrap();
    let after_checkpoint = watcher.data_version().unwrap();
    assert_ne!(after_checkpoint, before);
    assert_eq!(store.checkpoint(&github()).unwrap(), Some(later.clone()));

    // So is a listing that lost an item.
    store
        .replace_items(&github(), &listing[..1], &later)
        .unwrap();
    assert_ne!(watcher.data_version().unwrap(), after_checkpoint);
    assert_eq!(store.items().unwrap(), listing[..1]);
}

#[test]
fn a_listing_that_changes_one_item_or_claims_anothers_is_written() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&database(&dir)).unwrap();
    let checkpoint = Checkpoint::default();
    let listing = [item(&github(), "1", "One")];
    store
        .replace_items(&github(), &listing, &checkpoint)
        .unwrap();
    let renamed = [item(&github(), "1", "Renamed")];
    store
        .replace_items(&github(), &renamed, &checkpoint)
        .unwrap();
    assert_eq!(store.items().unwrap(), renamed);
    // The same item listed twice keeps the later copy, as before.
    let doubled = [
        item(&github(), "1", "First"),
        item(&github(), "1", "Second"),
    ];
    store
        .replace_items(&github(), &doubled, &checkpoint)
        .unwrap();
    assert_eq!(store.items().unwrap(), doubled[1..]);
}
