//! `cleanup auto` for a person: every scope, the next run, what is in
//! progress, and the history, with the reason a scope does nothing.
use super::*;
use crate::control::client::cleanup::auto::text as auto_text;
use crate::{
    config::{AutoScopes, Cleanup},
    control::protocol::cleanup::{AutoStatus, NextRun, Running},
    housekeeping::{
        JobKind, JobResult, Outcome, Record, Trigger,
        run::Phase,
        state::{self, Found, Skip, SkipReason},
    },
};
use chrono::{TimeZone, Utc};
use std::time::Duration;

fn status(found: Found, history: Vec<Record>) -> AutoStatus {
    let now = Utc.with_ymd_and_hms(2026, 12, 26, 12, 0, 0).unwrap();
    let mut state = state::State::default();
    state.grant_settings(
        AutoScopes {
            after_scan: false,
            schedule: true,
            ssh: false,
        },
        now,
    );
    state.history = history;
    state.jobs.files.last_attempt = Some(now);
    state.jobs.files.last_skip = Some(Skip {
        at: now,
        reason: SkipReason::OnBattery,
    });
    let cleanup = Cleanup {
        auto_after_scan: true,
        auto_every_hours: 24,
        ..Cleanup::default()
    };
    AutoStatus::new(
        &state::Read { found, state },
        &cleanup,
        None,
        now,
        Duration::from_secs(3600),
    )
}

fn removed(items: Vec<String>, more: usize) -> Record {
    Record {
        at: Utc.with_ymd_and_hms(2026, 12, 25, 12, 0, 0).unwrap(),
        host: None,
        id: serde_json::from_value(serde_json::json!(4)).unwrap(),
        items,
        kind: JobKind::Files,
        more,
        outcome: Outcome::Done,
        result: JobResult::Files {
            freed: 3 << 20,
            left: 1,
            removed: 2,
        },
        skipped: None,
        trigger: Trigger::Schedule,
    }
}

#[test]
fn it_says_each_scope_the_next_run_and_why_one_does_nothing() {
    let text = auto_text(&status(Found::Ok, Vec::new()));
    assert!(
        text.contains(
            "After a scan: on in the config file but not confirmed: confirm in Settings > Clean up"
        ),
        "{text}"
    );
    assert!(
        text.contains("Schedule: every 24 hours, next at "),
        "{text}"
    );
    assert!(text.contains("SSH devices: off"), "{text}");
    assert!(text.contains("Last skipped: "), "{text}");
    assert!(text.contains("(on battery)"), "{text}");
    assert!(
        text.ends_with("No automatic clean up has run yet"),
        "{text}"
    );
}

#[test]
fn the_history_names_what_each_run_removed() {
    let history = vec![removed(vec!["/w/lib/target".into(), "npm".into()], 3)];
    let text = auto_text(&status(Found::Ok, history));
    assert!(text.contains("History, newest first:"), "{text}");
    assert!(
        text.contains(
            "done, scheduled: removed 2, freed 3.0 MiB, 1 left (/w/lib/target, npm and 3 more)"
        ),
        "{text}"
    );
}

#[test]
fn another_version_s_state_file_is_said() {
    let text = auto_text(&status(Found::OtherVersion, Vec::new()));
    assert!(text.contains("another OFA version's"), "{text}");
}

#[test]
fn json_carries_the_whole_status_and_it_exits_done() {
    let status = status(Found::Ok, vec![removed(Vec::new(), 0)]);
    let output = auto_status(&status).unwrap();
    assert_eq!(output.status, 0);
    let json = output.json;
    assert_eq!(json["schedule"], "on");
    assert_eq!(json["after_scan"], "not_confirmed");
    assert_eq!(json["next"]["state"], "at");
    assert_eq!(json["last_skip"]["reason"], "on_battery");
    assert_eq!(json["history"][0]["outcome"], "done");
    assert_eq!(json["state_file"], "ok");
}

#[test]
fn names_from_the_file_or_a_window_cannot_drive_the_terminal() {
    let osc = "a\u{1b}]52;c;aGk=\u{7}b";
    let mut far = removed(vec![osc.into(), "c\nd\u{202E}e".into()], 0);
    far.host = Some("h\u{1b}[2Jost".into());
    let mut status = status(Found::Ok, vec![far]);
    status.running = Some(Running {
        id: serde_json::from_value(serde_json::json!(5)).unwrap(),
        kind: JobKind::Files,
        phase: Phase::Scanning,
        trigger: Some(Trigger::Schedule),
        window_title: "t\u{1b}]0;x\u{7}".into(),
    });
    let text = auto_text(&status);
    assert!(
        !text.contains('\u{1b}') && !text.contains('\u{7}'),
        "{text:?}"
    );
    assert!(!text.contains('\u{202E}'), "{text:?}");
    assert!(text.contains("a\\u{1b}]52;c;aGk=\\u{7}b"), "{text}");
    // The escaped newline stays on the record's line.
    assert!(text.contains("c\\nd"), "{text}");
}

#[test]
fn a_schedule_on_with_no_countable_interval_says_why() {
    let mut status = status(Found::Ok, Vec::new());
    status.every_hours = u64::MAX;
    status.next = NextRun::Off;
    let text = auto_text(&status);
    assert!(
        text.contains("not scheduled: the interval is out of range"),
        "{text}"
    );
}

#[test]
fn a_device_passed_over_says_where_and_why_instead_of_what_it_freed() {
    let mut skipped = removed(Vec::new(), 0);
    skipped.host = Some("user@b".into());
    skipped.result = JobResult::nothing(JobKind::Files);
    skipped.skipped = Some(crate::housekeeping::HostSkip::Unidentified);
    let text = auto_text(&status(Found::Ok, vec![skipped]));
    assert!(
        text.contains("on user@b: skipped, the device could not say which it is"),
        "{text}"
    );
    assert!(!text.contains("removed 0"), "{text}");
}
