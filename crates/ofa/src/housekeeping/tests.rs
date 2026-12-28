use super::*;
use crate::housekeeping::run::{Phase, Start};

mod consent;
mod devices;
mod due;
mod junk_consent;
mod junk_due;
mod junk_run;
mod lock;
mod lock_holder;
mod loop_check;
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

/// The schedule turned on and confirmed in Settings, as of [`at`]'s moment
/// a day ago.
fn armed(path: &std::path::Path) {
    let scopes = crate::config::AutoScopes {
        schedule: true,
        ..Default::default()
    };
    crate::housekeeping::state::update_at(path, |state| state.grant_settings(scopes, at(-24 * 60)))
        .unwrap();
}

/// A daily schedule's check at `now`, an hour after launch, with nothing in
/// its way.
fn check(now: chrono::DateTime<chrono::Utc>) -> schedule::Check {
    schedule::Check {
        every_hours: 24,
        facts: schedule::Facts {
            busy: false,
            countdown: false,
            drawer_open: false,
            local_peer: true,
        },
        junk: schedule::JunkCheck::default(),
        now,
        scopes: crate::config::AutoScopes {
            schedule: true,
            ..Default::default()
        },
        since_launch: std::time::Duration::from_secs(60 * 60),
    }
}
