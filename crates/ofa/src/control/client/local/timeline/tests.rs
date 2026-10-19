#![allow(clippy::unwrap_used)]
use super::*;
use crate::ledger::{NewEntry, RunMeta, Subject, TimelineKind, actor};

fn repo() -> Uuid {
    Uuid::new_v5(&Uuid::NAMESPACE_URL, b"/work/app/.git")
}

fn ledger(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("ledger.sqlite3");
    let mut store = Store::open(&path).unwrap();
    let run = Subject::Run {
        repo: repo(),
        run: "r1".into(),
    };
    let meta = RunMeta {
        branch: Some("377-icons".into()),
        ..RunMeta::default()
    };
    let dispatched = NewEntry::now(
        TimelineKind::Dispatched,
        actor::USER,
        serde_json::json!({"branch": "377-icons"}),
    );
    store.append(&run, &dispatched, Some(&meta)).unwrap();
    let prompted = NewEntry::now(
        TimelineKind::Prompted,
        actor::USER,
        serde_json::json!({"text": "fix\u{1b}[31m it"}),
    );
    store.append(&run, &prompted, None).unwrap();
    path
}

#[test]
fn a_run_prints_its_entries_with_metadata_and_a_cursor() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(dir.path());
    let output = read(&path, "r1", None, None, 50).unwrap();
    assert_eq!(output.status, 0);
    assert!(
        output
            .text
            .starts_with("run r1  branch 377-icons  review running")
    );
    assert!(output.text.contains("dispatched"));
    assert!(output.text.contains("377-icons"));
    // Payload text never carries terminal controls to the caller.
    assert!(!output.text.contains('\u{1b}'));
    let json = &output.json;
    assert_eq!(json["run"], "r1");
    assert_eq!(json["repo"], repo().hyphenated().to_string());
    assert_eq!(json["review"], "running");
    assert_eq!(json["entries"].as_array().unwrap().len(), 2);
    assert_eq!(json["entries"][0]["kind"], "dispatched");
    assert_eq!(json["next"], json["entries"][1]["seq"]);
}

#[test]
fn after_continues_past_a_cursor_and_exits_4_at_the_end() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(dir.path());
    let first = read(&path, "r1", None, None, 1).unwrap();
    assert_eq!(first.json["entries"][0]["kind"], "prompted");
    let start = read(&path, "r1", None, Some(0), 1).unwrap();
    assert_eq!(start.json["entries"][0]["kind"], "dispatched");
    let cursor = start.json["next"].as_i64().unwrap();
    let rest = read(&path, "r1", None, Some(cursor), 50).unwrap();
    assert_eq!(rest.json["entries"].as_array().unwrap().len(), 1);
    let end = rest.json["next"].as_i64().unwrap();
    let none = read(&path, "r1", None, Some(end), 50).unwrap();
    assert_eq!(none.status, crate::control::client::exit::NOTHING);
    assert_eq!(none.json["next"], end);
}

#[test]
fn another_repository_or_a_missing_ledger_finds_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(dir.path());
    let elsewhere = read(&path, "r1", Some(Uuid::nil()), None, 50).unwrap();
    assert_eq!(elsewhere.status, crate::control::client::exit::NOTHING);
    let missing = dir.path().join("none.sqlite3");
    let output = read(&missing, "r1", None, None, 50).unwrap();
    assert_eq!(output.status, crate::control::client::exit::NOTHING);
    assert!(!missing.exists());
}

#[test]
fn find_keeps_matching_entries_and_the_cursor_of_what_was_read() {
    let dir = tempfile::tempdir().unwrap();
    let path = ledger(dir.path());
    let all = read(&path, "r1", None, None, 50).unwrap();
    let found = read_matching(&path, "r1", None, None, 50, Some("PROMPTED")).unwrap();
    assert_eq!(found.json["entries"].as_array().unwrap().len(), 1);
    assert_eq!(found.json["entries"][0]["kind"], "prompted");
    assert_eq!(found.json["next"], all.json["next"]);
    let by_payload = read_matching(&path, "r1", None, None, 50, Some("377-ICONS")).unwrap();
    assert_eq!(by_payload.json["entries"][0]["kind"], "dispatched");
    let none = read_matching(&path, "r1", None, None, 50, Some("zzz")).unwrap();
    assert_eq!(none.status, 4);
    assert!(none.text.contains("match"));
}
