use super::*;
use crate::housekeeping::run::{Phase, Start};

mod consent;
mod run;
mod state;
mod writer;

/// What a run of this machine started by `trigger` claims with.
fn start(trigger: Option<Trigger>) -> Start {
    Start {
        host: None,
        kind: JobKind::Files,
        phase: Phase::Scanning,
        trigger,
        window: gpui::WindowId::from(7),
        window_title: "OFA".into(),
    }
}

/// A history record of `kind` with `id` naming `items`.
fn record(kind: JobKind, id: u64, items: Vec<String>) -> Record {
    serde_json::from_value(serde_json::json!({
        "at": "2026-12-26T10:00:00Z",
        "host": null,
        "id": id,
        "items": items,
        "kind": kind,
        "more": 0,
        "outcome": "done",
        "result": JobResult::nothing(kind),
        "trigger": { "by": "schedule" },
    }))
    .unwrap()
}

/// A time `minutes` after a fixed moment.
fn at(minutes: i64) -> chrono::DateTime<chrono::Utc> {
    chrono::DateTime::parse_from_rfc3339("2026-12-26T10:00:00Z")
        .unwrap()
        .with_timezone(&chrono::Utc)
        + chrono::Duration::minutes(minutes)
}

/// `housekeeping.json` in a fresh directory, which lives as long as the
/// returned guard.
fn state_file() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("housekeeping.json");
    (dir, path)
}
