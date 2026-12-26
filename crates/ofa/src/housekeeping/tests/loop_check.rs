//! The loop's check and the config hook as they run off the UI thread: the
//! state path is resolved before records leave the queue, the config is
//! read when the work runs, not when it was queued, and a write happens
//! only when the state under the lock still changes.
use super::*;
use crate::{
    config::{AutoScopes, Cleanup},
    housekeeping::{
        run::{requeue, take_pending},
        schedule::{Checked, check_with, follow_with},
        state::{read_at, update_if_at},
    },
};

fn daily() -> Cleanup {
    Cleanup {
        auto_every_hours: 24,
        ..Cleanup::default()
    }
}

fn hour() -> std::time::Duration {
    std::time::Duration::from_secs(60 * 60)
}

fn schedule_on() -> AutoScopes {
    AutoScopes {
        schedule: true,
        ..Default::default()
    }
}

#[test]
fn records_stay_queued_when_the_state_path_is_unknown() {
    requeue(vec![record(JobKind::Files, 7, Vec::new())]);
    let checked = check_with(
        || Err(crate::Error::MissingStateRoot),
        || Ok(daily()),
        Some(check(at(0)).facts),
        hour(),
        at(0),
        || None,
    );
    assert!(matches!(checked, Err(crate::Error::MissingStateRoot)));
    let waiting = take_pending();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].id, record(JobKind::Files, 7, Vec::new()).id);
}

#[test]
fn the_check_follows_the_config_it_reads_when_it_runs() {
    let (_dir, path) = state_file();
    armed(&path);
    let facts = Some(check(at(0)).facts);
    let checked = check_with(
        || Ok(path.clone()),
        || Ok(daily()),
        facts,
        hour(),
        at(0),
        || None,
    );
    assert_eq!(checked.unwrap(), Some(Checked::Due));
    // Turned off in the file: disarmed, nothing due.
    let checked = check_with(
        || Ok(path.clone()),
        || Ok(Cleanup::default()),
        facts,
        hour(),
        at(0),
        || None,
    );
    assert_eq!(checked.unwrap(), Some(Checked::Off));
    assert!(!read_at(&path).state.active(schedule_on()).schedule);
}

#[test]
fn a_config_that_cannot_be_read_disarms_nothing_but_writes_the_records() {
    let (_dir, path) = state_file();
    armed(&path);
    requeue(vec![record(JobKind::Files, 8, Vec::new())]);
    let checked = check_with(
        || Ok(path.clone()),
        || Err(crate::Error::MissingStateRoot),
        Some(check(at(0)).facts),
        hour(),
        at(0),
        || None,
    );
    assert!(checked.is_err());
    let state = read_at(&path).state;
    assert!(state.active(schedule_on()).schedule);
    assert_eq!(state.history.len(), 1);
    assert!(take_pending().is_empty());
}

#[test]
fn with_no_window_the_check_only_writes_the_records() {
    let (_dir, path) = state_file();
    requeue(vec![record(JobKind::Files, 9, Vec::new())]);
    let checked = check_with(
        || Ok(path.clone()),
        || Ok(daily()),
        None,
        hour(),
        at(0),
        || None,
    );
    assert_eq!(checked.unwrap(), None);
    assert_eq!(read_at(&path).state.history.len(), 1);
}

#[test]
fn the_hook_follows_the_config_read_when_it_runs() {
    let (_dir, path) = state_file();
    armed(&path);
    // Confirmed since the hook was queued: the file now says on.
    assert!(!follow_with(|| Ok(path.clone()), || Ok(schedule_on())).unwrap());
    assert!(read_at(&path).state.active(schedule_on()).schedule);
    // An unreadable config disarms nothing.
    assert!(follow_with(|| Ok(path.clone()), || Err(crate::Error::MissingStateRoot)).is_err());
    assert!(read_at(&path).state.active(schedule_on()).schedule);
    // Turned off: disarmed.
    assert!(follow_with(|| Ok(path.clone()), || Ok(AutoScopes::default())).unwrap());
    assert!(!read_at(&path).state.active(schedule_on()).schedule);
}

#[test]
fn an_update_with_nothing_to_change_writes_nothing() {
    let (_dir, path) = state_file();
    armed(&path);
    let before = std::fs::read(&path).unwrap();
    // A second window's hook found it disarmed already: no rewrite.
    update_if_at(&path, |_| ((), false)).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    // A broken file is left where it is when nothing changes.
    std::fs::write(&path, "not json").unwrap();
    update_if_at(&path, |_| ((), false)).unwrap();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json");
    // A change is written.
    update_if_at(&path, |state| {
        state.push_record(record(JobKind::Files, 10, Vec::new()));
        ((), true)
    })
    .unwrap();
    assert_eq!(read_at(&path).state.history.len(), 1);
}
