//! `cleanup auto`: its wire form, what each scope reads as, the next run,
//! and a reply bounded whatever the history holds.
use super::*;
use crate::{
    config::{AutoScopes, Cleanup},
    housekeeping::{
        JobKind, JobResult, MAX_RECORD_ITEMS, Outcome, Record, Trigger,
        run::{self, Phase, Start},
        state::{self, Found, MAX_RECORDS},
    },
};
use chrono::{DateTime, TimeZone, Utc};
use std::time::Duration;

fn at(hours: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 26, 0, 0, 0).unwrap() + chrono::Duration::hours(hours)
}

fn read(scopes: AutoScopes) -> state::Read {
    let mut state = state::State::default();
    state.grant_settings(scopes, at(0));
    state::Read {
        found: Found::Ok,
        state,
    }
}

const SCHEDULE: AutoScopes = AutoScopes {
    after_scan: false,
    schedule: true,
    ssh: false,
};

fn daily() -> Cleanup {
    Cleanup {
        auto_after_scan: true,
        auto_every_hours: 24,
        ..Cleanup::default()
    }
}

const LONG_AGO: Duration = Duration::from_secs(3600);

fn record(items: Vec<String>) -> Record {
    Record {
        at: at(1),
        host: None,
        id: serde_json::from_value(json!(7)).unwrap(),
        items,
        kind: JobKind::Files,
        more: 0,
        outcome: Outcome::Done,
        result: JobResult::Files {
            freed: 1 << 30,
            left: 0,
            removed: 3,
        },
        skipped: None,
        trigger: Trigger::Schedule,
    }
}

#[test]
fn auto_has_a_stable_wire_form_and_takes_no_fields() {
    let auto: Request = serde_json::from_str(&call(r#"{"op":"auto"}"#)).unwrap();
    assert!(matches!(
        auto,
        Request::Cleanup(Call {
            op: CleanupOp::Auto {},
            ..
        })
    ));
    assert_eq!(auto.wait_seconds(), 0);
    let Request::Cleanup(call_auto) = &auto else {
        unreachable!()
    };
    assert_eq!(
        serde_json::to_value(&call_auto.op).unwrap(),
        json!({"op": "auto"})
    );
    // Nothing turns it on, runs it or cancels it from here.
    for invalid in [
        r#"{"op":"auto","on":true}"#,
        r#"{"op":"auto_on"}"#,
        r#"{"op":"auto_run"}"#,
        r#"{"op":"auto_cancel"}"#,
    ] {
        assert!(
            serde_json::from_str::<Request>(&call(invalid)).is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn a_scope_on_in_the_config_but_not_armed_reads_not_confirmed() {
    let status = AutoStatus::new(&read(SCHEDULE), &daily(), None, at(2), LONG_AGO);
    assert_eq!(status.schedule, ScopeState::On);
    assert_eq!(status.after_scan, ScopeState::NotConfirmed);
    assert_eq!(status.ssh, ScopeState::Off);
    assert_eq!(status.every_hours, 24);
    assert_eq!(status.state_file, Found::Ok);
}

#[test]
fn the_next_run_follows_the_stamp_the_grace_and_the_consent() {
    let mut armed = read(SCHEDULE);
    // Never run: due once the grace is over, not before.
    let status = AutoStatus::new(&armed, &daily(), None, at(2), LONG_AGO);
    assert_eq!(status.next, NextRun::Now);
    let status = AutoStatus::new(&armed, &daily(), None, at(2), Duration::ZERO);
    assert!(matches!(status.next, NextRun::At { grace: true, .. }));
    armed.state.jobs.files.last_attempt = Some(at(1));
    let status = AutoStatus::new(&armed, &daily(), None, at(2), LONG_AGO);
    assert_eq!(
        status.next,
        NextRun::At {
            at: at(25),
            grace: false
        }
    );
    assert_eq!(status.last_attempt, Some(at(1)));
    // Not confirmed, or no interval: no next run.
    let unarmed = read(AutoScopes::default());
    let status = AutoStatus::new(&unarmed, &daily(), None, at(2), LONG_AGO);
    assert_eq!(status.next, NextRun::Off);
    let status = AutoStatus::new(&armed, &Cleanup::default(), None, at(2), LONG_AGO);
    assert_eq!(
        (status.schedule, status.next),
        (ScopeState::Off, NextRun::Off)
    );
}

#[test]
fn the_run_in_progress_is_named() {
    let claim = run::claim(Start {
        host: None,
        kind: JobKind::Files,
        phase: Phase::Countdown,
        trigger: Some(Trigger::Schedule),
        window: gpui::WindowId::from(3),
        window_title: "OFA".into(),
    })
    .unwrap();
    let status = AutoStatus::new(&read(SCHEDULE), &daily(), run::active(), at(2), LONG_AGO);
    let running = status.running.unwrap();
    assert_eq!(running.phase, Phase::Countdown);
    assert_eq!(running.trigger, Some(Trigger::Schedule));
    assert_eq!(running.window_title, "OFA");
    claim.pass_on();
}

#[test]
fn a_reply_stays_bounded_whatever_the_history_holds() {
    let mut full = read(SCHEDULE);
    let long = "é".repeat(4096);
    full.state.history = (0..2 * MAX_RECORDS)
        .map(|_| record(vec![long.clone(); MAX_RECORD_ITEMS]))
        .collect();
    let status = AutoStatus::new(&full, &daily(), None, at(2), LONG_AGO);
    let first = &status.history[0];
    assert_eq!(first.items.len(), REPLY_ITEMS);
    assert_eq!(first.more, MAX_RECORD_ITEMS - REPLY_ITEMS);
    assert!(first.items[0].len() <= REPLY_ITEM_BYTES);
    assert!(first.items[0].ends_with('\u{2026}'));
    let reply = Response::Cleanup {
        reply: Reply::Auto {
            status: Box::new(status),
        },
    };
    let wire = serde_json::to_vec(&reply).unwrap();
    #[cfg(unix)]
    assert!(wire.len() < MAX_MESSAGE / 2, "{}", wire.len());
    assert_eq!(serde_json::from_slice::<Response>(&wire).unwrap(), reply);
}

#[test]
fn a_hand_edited_history_is_capped_as_the_writer_caps_it() {
    let mut full = read(SCHEDULE);
    full.state.history = (0..1000).map(|_| record(vec!["npm".into()])).collect();
    let status = AutoStatus::new(&full, &daily(), None, at(2), LONG_AGO);
    assert_eq!(status.history.len(), MAX_RECORDS);
}

#[test]
fn every_name_a_reply_carries_is_bounded() {
    let mut full = read(SCHEDULE);
    let long = "x".repeat(100_000);
    let mut far = record(Vec::new());
    far.host = Some(long.clone());
    far.trigger = Trigger::PhoneRunNow {
        device_id: long.clone(),
    };
    full.state.history = vec![far];
    let claim = run::claim(Start {
        host: None,
        kind: JobKind::Files,
        phase: Phase::Scanning,
        trigger: Some(Trigger::PhoneRunNow {
            device_id: long.clone(),
        }),
        window: gpui::WindowId::from(3),
        window_title: long,
    })
    .unwrap();
    let status = AutoStatus::new(&full, &daily(), run::active(), at(2), LONG_AGO);
    claim.pass_on();
    let first = &status.history[0];
    assert!(first.host.as_ref().unwrap().len() <= REPLY_ITEM_BYTES);
    let Trigger::PhoneRunNow { device_id } = &first.trigger else {
        panic!("{:?}", first.trigger);
    };
    assert!(device_id.len() <= REPLY_ITEM_BYTES);
    let running = status.running.as_ref().unwrap();
    assert!(running.window_title.len() <= REPLY_ITEM_BYTES);
    let Some(Trigger::PhoneRunNow { device_id }) = &running.trigger else {
        panic!("{:?}", running.trigger);
    };
    assert!(device_id.len() <= REPLY_ITEM_BYTES);
}
