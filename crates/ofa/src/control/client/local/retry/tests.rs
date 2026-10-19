#![allow(clippy::unwrap_used)]
use super::*;
use crate::ledger::{Entry, TimelineKind};
use uuid::Uuid;

fn entry(seq: i64, kind: TimelineKind, payload: serde_json::Value) -> Entry {
    Entry {
        seq,
        repo: Uuid::nil(),
        run: "r1".into(),
        at: chrono::Utc::now(),
        kind,
        actor: "app".into(),
        payload,
    }
}

fn failed(seq: i64, top: &[&str]) -> Entry {
    entry(
        seq,
        TimelineKind::GateFailed,
        serde_json::json!({ "gate": "checks", "round": 1, "top": top }),
    )
}

#[test]
fn the_note_quotes_the_newest_findings_once_on_one_line() {
    let entries = [
        failed(1, &["old: first", "shared: boom"]),
        entry(2, TimelineKind::FixTaskCreated, serde_json::json!({})),
        failed(3, &["shared: boom", "new: second"]),
    ];
    let note = note("r1", &entries);
    assert!(note.starts_with("An earlier attempt (run r1) failed its quality gates."));
    assert!(
        note.ends_with("shared: boom | new: second | old: first"),
        "{note}"
    );
    assert!(!note.contains('\n'));
}

#[test]
fn no_failed_gate_means_no_note_and_the_note_is_bounded() {
    assert_eq!(note("r1", &[]), "");
    let quiet = [entry(1, TimelineKind::GatePassed, serde_json::json!({}))];
    assert_eq!(note("r1", &quiet), "");
    let long = "x".repeat(160);
    let many = [failed(1, &[&long, &long, &long]), failed(2, &[&long])];
    assert!(note("r1", &many).chars().count() <= MAX_NOTE / 4);
}
