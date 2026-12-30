//! The holder of a run lock a run outside the loop took: it keeps the lock
//! while the run goes on, writes the records once it ended, and lets the
//! lock go then, or at once when no run began.
use super::*;
use crate::housekeeping::{lock::try_run_lock, schedule::hold_with};
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::Duration;

const POLL: Duration = Duration::from_millis(5);

#[test]
fn the_lock_is_kept_until_the_run_ends_then_let_go_after_the_records() {
    let (_dir, path) = state_file();
    let lock = try_run_lock(&path).unwrap().unwrap();
    let ended = Arc::new(AtomicBool::new(false));
    let (after, drained) = mpsc::channel();
    let ending = ended.clone();
    let held = hold_with(
        lock,
        || true,
        move || ending.load(Ordering::Acquire),
        POLL,
        move || after.send(()).unwrap(),
    )
    .unwrap();
    std::thread::sleep(POLL * 10);
    assert!(
        try_run_lock(&path).unwrap().is_none(),
        "kept while the run goes on"
    );
    assert!(drained.try_recv().is_err());
    ended.store(true, Ordering::Release);
    held.join().unwrap();
    drained.try_recv().unwrap();
    assert!(
        crate::housekeeping::lock::frees_soon(&path),
        "let go once it ended"
    );
}

#[test]
fn a_run_that_never_began_lets_the_lock_go_at_once_and_writes_nothing() {
    let (_dir, path) = state_file();
    let lock = try_run_lock(&path).unwrap().unwrap();
    let (after, drained) = mpsc::channel();
    let held = hold_with(
        lock,
        || false,
        || false,
        POLL,
        move || after.send(()).unwrap(),
    )
    .unwrap();
    held.join().unwrap();
    assert!(drained.try_recv().is_err());
    assert!(crate::housekeeping::lock::frees_soon(&path));
}
