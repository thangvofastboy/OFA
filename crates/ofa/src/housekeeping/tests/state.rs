//! The state file: a round trip, a file that fails closed, and the
//! history's caps.
use super::*;
use crate::housekeeping::state::{
    Found, MAX_BYTES, MAX_ITEM_CHARS, MAX_PHONES, MAX_RECORDS, State, VERSION, read_at, update_at,
};
use std::fs;

fn armed_schedule() -> State {
    let mut state = State::default();
    state.consent.files.schedule.armed = true;
    state.consent.files.schedule.settings = Some(at(0));
    state
}

#[test]
fn what_is_written_reads_back() {
    let (_dir, path) = state_file();
    assert_eq!(read_at(&path).found, Found::Missing);
    update_at(&path, |state| {
        *state = armed_schedule();
        state.push_record(record(JobKind::Files, 1, vec!["a".into()]));
    })
    .unwrap();
    let read = read_at(&path);
    assert_eq!(read.found, Found::Ok);
    assert_eq!(read.state.version, VERSION);
    assert!(read.state.consent.files.schedule.armed);
    assert_eq!(read.state.history.len(), 1);
}

#[test]
fn a_broken_or_oversized_file_reads_as_no_consent() {
    let (_dir, path) = state_file();
    let full = serde_json::to_string(&armed_schedule()).unwrap();
    let oversized = format!("{full}{}", " ".repeat(MAX_BYTES as usize));
    for text in [
        &full[..full.len() / 2],
        "not json",
        "[]",
        "{\"consent\": {}}",
        "{\"version\": 1, \"consent\": 7}",
        oversized.as_str(),
    ] {
        fs::write(&path, text).unwrap();
        let read = read_at(&path);
        assert_eq!(read.found, Found::Bad, "{:.40}", text);
        assert_eq!(read.state, State::default());
        // Reading never moves it aside.
        assert!(path.exists());
    }
}

#[test]
fn another_version_s_file_reads_as_no_consent() {
    let (_dir, path) = state_file();
    let mut theirs = serde_json::to_value(armed_schedule()).unwrap();
    theirs["version"] = 2.into();
    fs::write(&path, theirs.to_string()).unwrap();
    let read = read_at(&path);
    assert_eq!(read.found, Found::OtherVersion);
    assert!(!read.state.consent.files.schedule.armed);
}

#[test]
fn twenty_records_are_kept_per_kind_newest_first() {
    let mut state = State::default();
    for id in 0..25 {
        state.push_record(record(JobKind::Files, id, Vec::new()));
    }
    for id in 100..103 {
        state.push_record(record(JobKind::Processes, id, Vec::new()));
    }
    let files: Vec<_> = state
        .history
        .iter()
        .filter(|record| record.kind == JobKind::Files)
        .collect();
    assert_eq!(files.len(), MAX_RECORDS);
    assert_eq!(serde_json::to_value(files[0].id).unwrap(), 24);
    // A junk processes run is kept and shown beside them.
    let processes = state
        .history
        .iter()
        .filter(|record| record.kind == JobKind::Processes)
        .count();
    assert_eq!(processes, 3);
    assert_eq!(state.history[0].kind, JobKind::Processes);
}

#[test]
fn a_record_s_names_are_clipped() {
    let mut state = State::default();
    let mut items: Vec<String> = (0..MAX_RECORD_ITEMS + 5).map(|n| n.to_string()).collect();
    items[0] = "é".repeat(MAX_ITEM_CHARS + 10);
    state.push_record(record(JobKind::Files, 1, items));
    let kept = &state.history[0];
    assert_eq!(kept.items.len(), MAX_RECORD_ITEMS);
    assert_eq!(kept.more, 5);
    assert_eq!(kept.items[0].chars().count(), MAX_ITEM_CHARS);
}

#[test]
fn a_full_history_still_reads_back_with_its_consent() {
    let (_dir, path) = state_file();
    update_at(&path, |state| {
        *state = armed_schedule();
        for id in 0..(2 * MAX_RECORDS as u64) {
            let kind = if id % 2 == 0 {
                JobKind::Files
            } else {
                JobKind::Processes
            };
            let items = (0..MAX_RECORD_ITEMS)
                .map(|n| format!("{n}{}", "\"/x".repeat(MAX_ITEM_CHARS)))
                .collect();
            state.push_record(record(kind, id, items));
        }
    })
    .unwrap();
    assert!(fs::metadata(&path).unwrap().len() < MAX_BYTES);
    let read = read_at(&path);
    assert_eq!(read.found, Found::Ok);
    assert!(read.state.consent.files.schedule.armed);
    assert!(!read.state.history.is_empty());
}

#[test]
fn a_file_that_cannot_be_read_now_is_not_taken_for_broken() {
    let (_dir, path) = state_file();
    // There but unreadable: a directory stands in for EACCES and the like.
    fs::create_dir(&path).unwrap();
    let read = read_at(&path);
    assert_eq!(read.found, Found::Unreadable);
    assert_eq!(read.state, State::default());
}

#[test]
fn a_newer_record_or_skip_is_left_out_not_the_file() {
    let (_dir, path) = state_file();
    let good = serde_json::to_value(record(JobKind::Files, 7, vec!["a".into()])).unwrap();
    let mut newer_kind = good.clone();
    newer_kind["kind"] = "disks".into();
    let mut newer_trigger = good.clone();
    newer_trigger["trigger"] = serde_json::json!({ "by": "watch" });
    let file = serde_json::json!({
        "version": 1,
        "consent": { "files": { "schedule": { "armed": true } } },
        "jobs": { "files": { "last_skip": { "at": "2026-12-26T10:00:00Z", "reason": "solar" } } },
        "history": [newer_kind, good, newer_trigger],
    });
    fs::write(&path, file.to_string()).unwrap();
    let read = read_at(&path);
    assert_eq!(read.found, Found::Ok);
    assert!(read.state.consent.files.schedule.armed);
    assert_eq!(read.state.history.len(), 1);
    assert_eq!(serde_json::to_value(read.state.history[0].id).unwrap(), 7);
    assert_eq!(read.state.jobs.files.last_skip, None);
}

#[test]
fn phone_stamps_keep_the_newest_per_scope() {
    let (_dir, path) = state_file();
    update_at(&path, |state| {
        for n in 0..(MAX_PHONES as i64 + 8) {
            state
                .consent
                .files
                .schedule
                .phones
                .insert(format!("phone-{n:02}"), at(n));
        }
    })
    .unwrap();
    let phones = read_at(&path).state.consent.files.schedule.phones;
    assert_eq!(phones.len(), MAX_PHONES);
    assert!(!phones.contains_key("phone-07"), "the oldest went");
    assert!(phones.contains_key("phone-08"));
    assert!(phones.contains_key(&format!("phone-{:02}", MAX_PHONES + 7)));
}

#[test]
fn a_record_s_count_of_left_out_names_never_overflows() {
    let mut state = State::default();
    let mut full = record(
        JobKind::Files,
        1,
        (0..MAX_RECORD_ITEMS + 5).map(|n| n.to_string()).collect(),
    );
    full.more = usize::MAX;
    state.push_record(full);
    assert_eq!(state.history[0].more, usize::MAX);
}
