//! The cross-process run lock: a second holder, standing in for another OFA
//! process, is skipped with `other_process`, and due is checked again under
//! the lock before the attempt is stamped.
use super::*;
use crate::housekeeping::{
    lock::try_run_lock,
    schedule::{Begun, begin_at, started_at},
    state::{SkipReason, read_at, update_at},
};

#[test]
fn a_second_holder_does_not_get_the_lock_until_the_first_lets_go() {
    let (_dir, path) = state_file();
    let first = try_run_lock(&path).unwrap().unwrap();
    assert!(try_run_lock(&path).unwrap().is_none());
    drop(first);
    assert!(crate::housekeeping::lock::frees_soon(&path));
}

#[test]
fn the_run_lock_is_its_own_file_beside_the_state() {
    let (dir, path) = state_file();
    let _held = try_run_lock(&path).unwrap().unwrap();
    assert!(dir.path().join("housekeeping.lock").exists());
    // The state lock is another file: writing the state is not blocked.
    update_at(&path, |_| ()).unwrap();
}

#[test]
fn a_due_run_with_the_lock_held_elsewhere_is_skipped_as_another_process() {
    let (_dir, path) = state_file();
    armed(&path);
    let _other = try_run_lock(&path).unwrap().unwrap();
    let begun = begin_at(&path, &check(at(0))).unwrap();
    assert!(matches!(begun, Begun::Skipped(SkipReason::OtherProcess)));
    let stamps = read_at(&path).state.jobs.files;
    assert_eq!(stamps.last_attempt, None);
    assert_eq!(stamps.last_skip.unwrap().reason, SkipReason::OtherProcess);
}

#[test]
fn begin_holds_the_lock_and_a_window_taking_the_run_stamps_it() {
    let (_dir, path) = state_file();
    armed(&path);
    let Begun::Ready(ready) = begin_at(&path, &check(at(0))).unwrap() else {
        panic!("a due run begins");
    };
    assert_eq!(ready.at, at(0));
    // Not before a window took it.
    assert_eq!(read_at(&path).state.jobs.files.last_attempt, None);
    assert!(try_run_lock(&path).unwrap().is_none());
    started_at(&path, &ready, Ok(())).unwrap();
    assert_eq!(read_at(&path).state.jobs.files.last_attempt, Some(at(0)));
    drop(ready);
    assert!(crate::housekeeping::lock::frees_soon(&path));
}

#[test]
fn a_run_no_window_took_keeps_its_interval_and_says_why() {
    let (_dir, path) = state_file();
    armed(&path);
    let Begun::Ready(ready) = begin_at(&path, &check(at(0))).unwrap() else {
        panic!("a due run begins");
    };
    started_at(&path, &ready, Err(SkipReason::DrawerOpen)).unwrap();
    let files = read_at(&path).state.jobs.files;
    assert_eq!(files.last_attempt, None);
    let skip = files.last_skip.unwrap();
    assert_eq!((skip.at, skip.reason), (at(0), SkipReason::DrawerOpen));
    drop(ready);
    // Still due at the next check.
    assert!(matches!(
        begin_at(&path, &check(at(15))).unwrap(),
        Begun::Ready(_)
    ));
}

#[test]
fn due_is_checked_again_under_the_lock() {
    let (_dir, path) = state_file();
    armed(&path);
    // Another process ran it a moment ago, after this one's check.
    update_at(&path, |state| state.jobs.files.last_attempt = Some(at(-1))).unwrap();
    let begun = begin_at(&path, &check(at(0))).unwrap();
    assert!(matches!(begun, Begun::NotDue));
    assert_eq!(read_at(&path).state.jobs.files.last_attempt, Some(at(-1)));
    // Nothing held: the next check may take the lock.
    assert!(crate::housekeeping::lock::frees_soon(&path));
}

#[test]
fn begin_never_runs_what_is_not_armed() {
    let (_dir, path) = state_file();
    let begun = begin_at(&path, &check(at(0))).unwrap();
    assert!(matches!(begun, Begun::NotDue));
    assert_eq!(read_at(&path).state.jobs.files.last_attempt, None);
}
