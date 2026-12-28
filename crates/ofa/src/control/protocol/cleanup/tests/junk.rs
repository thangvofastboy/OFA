//! `cleanup junk`: its wire form, what each scope reads as, a history of
//! junk runs only, and a listing that survives the wire.
use super::*;
use crate::control::protocol::cleanup::{JunkStatus, Listing, Platform};
use crate::{
    config::Cleanup,
    housekeeping::{
        JobKind, JobResult, Outcome, Record, Trigger,
        state::{self, Found, Granter, junk::JunkScope},
    },
    junk::{Sample, Sampled, Why},
};
use chrono::{TimeZone, Utc};
use std::time::Duration;

fn record(kind: JobKind) -> Record {
    Record {
        at: Utc.with_ymd_and_hms(2026, 12, 28, 0, 0, 0).unwrap(),
        host: None,
        id: serde_json::from_value(json!(3)).unwrap(),
        items: vec!["vite (closed pane)".into()],
        kind,
        more: 0,
        outcome: Outcome::Done,
        result: JobResult::nothing(kind),
        skipped: None,
        trigger: Trigger::Schedule,
    }
}

#[test]
fn the_op_reads_list_and_refuses_other_fields() {
    let parse = |op: &str| serde_json::from_str::<Request>(&call(op));
    let Request::Cleanup(call) = parse(r#"{"op":"junk"}"#).unwrap() else {
        panic!()
    };
    assert_eq!(call.op, CleanupOp::Junk { list: false });
    let Request::Cleanup(call) = parse(r#"{"op":"junk","list":true}"#).unwrap() else {
        panic!()
    };
    assert_eq!(call.op, CleanupOp::Junk { list: true });
    assert!(parse(r#"{"op":"junk","run":true}"#).is_err());
}

#[test]
fn scopes_read_as_armed_and_history_keeps_junk_runs_only() {
    let now = Utc.with_ymd_and_hms(2026, 12, 28, 12, 0, 0).unwrap();
    let mut state = state::State::default();
    state
        .grant_junk(JunkScope::Schedule, &Granter::Settings, now)
        .unwrap();
    state.history = vec![record(JobKind::Processes), record(JobKind::Files)];
    let cleanup = Cleanup {
        junk_docker: true,
        junk_every_minutes: 15,
        ..Cleanup::default()
    };
    let status = JunkStatus::new(
        &state::Read {
            found: Found::Ok,
            state,
        },
        &cleanup,
        None,
        now,
        Duration::from_secs(3600),
    );
    assert_eq!(status.schedule, ScopeState::On);
    assert_eq!(status.docker, ScopeState::NotConfirmed);
    assert_eq!(status.every_minutes, 15);
    assert_eq!(status.next, NextRun::Now, "never attempted");
    assert_eq!(status.history.len(), 1);
    assert_eq!(status.history[0].kind, JobKind::Processes);
    assert_eq!(status.platform, Platform::here());
    assert!(status.list.is_none());
}

#[test]
fn off_unarmed_reads_off() {
    let status = JunkStatus::new(
        &state::Read {
            found: Found::Missing,
            state: state::State::default(),
        },
        &Cleanup::default(),
        None,
        Utc::now(),
        Duration::MAX,
    );
    assert_eq!(
        (status.schedule, status.docker),
        (ScopeState::Off, ScopeState::Off)
    );
    assert_eq!(status.next, NextRun::Off);
}

#[test]
fn a_listing_has_a_stable_wire_form() {
    let list = Listing::Listed {
        sample: Sample {
            candidates: vec![
                Sampled::Process {
                    age_secs: 900,
                    memory: 1 << 20,
                    name: "node".into(),
                    pid: 42,
                    why: Why::LeftByOfa,
                },
                Sampled::Docker {
                    name: "shop".into(),
                },
            ],
            more: 2,
        },
    };
    let wire = serde_json::to_value(&list).unwrap();
    assert_eq!(
        wire,
        json!({
            "state": "listed",
            "candidates": [
                {"what": "process", "age_secs": 900, "memory": 1048576, "name": "node", "pid": 42, "why": "left_by_ofa"},
                {"what": "docker", "name": "shop"},
            ],
            "more": 2,
        })
    );
    assert_eq!(serde_json::from_value::<Listing>(wire).unwrap(), list);
}
