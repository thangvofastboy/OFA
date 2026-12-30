//! A phone's run now and its run lock: a start keeps the lock in the holder
//! and stamps the attempt, a refusal lets it go, and a job the UI thread did
//! not answer in time keeps the lock until it answers late or is dropped.
use crate::housekeeping::{
    lock::{RunLock, try_run_lock},
    run::RunId,
    state::SkipReason,
};
use crate::remote::{
    api::Failure,
    pump::{
        Answer,
        auto_run::{Started, settle},
    },
};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
    mpsc,
};
use std::time::Duration;

const SOON: Duration = Duration::from_millis(20);

fn run_id(id: u64) -> RunId {
    serde_json::from_value(serde_json::json!(id)).unwrap()
}

/// A lock in a fresh directory, and a way to take it again.
fn lock() -> (tempfile::TempDir, std::path::PathBuf, RunLock) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("housekeeping.json");
    let lock = try_run_lock(&path).unwrap().unwrap();
    (dir, path, lock)
}

type Held = Arc<Mutex<Option<(RunLock, Started)>>>;

fn holder() -> (Held, impl FnOnce(RunLock, Started)) {
    let held: Held = Arc::default();
    let into = held.clone();
    (held, move |lock, started| {
        *into.lock().unwrap() = Some((lock, started))
    })
}

fn counter() -> (Arc<AtomicUsize>, impl FnOnce() + Send + 'static) {
    let count = Arc::new(AtomicUsize::new(0));
    let counting = count.clone();
    (count, move || {
        counting.fetch_add(1, Ordering::SeqCst);
    })
}

#[test]
fn a_start_stamps_the_attempt_and_hands_the_lock_to_the_holder() {
    let (_dir, path, lock) = lock();
    let (reply, sent) = mpsc::sync_channel(1);
    reply.send(Ok(Answer::AutoStarted(Ok(run_id(4))))).unwrap();
    let (stamps, stamp) = counter();
    let (held, hold) = holder();
    assert_eq!(settle(lock, sent, SOON, stamp, hold), Ok(Ok(run_id(4))));
    assert_eq!(stamps.load(Ordering::SeqCst), 1);
    let (lock, started) = held.lock().unwrap().take().unwrap();
    assert!(started());
    assert!(
        try_run_lock(&path).unwrap().is_none(),
        "the holder keeps it"
    );
    drop(lock);
}

#[test]
fn a_refusal_lets_the_lock_go_and_stamps_nothing() {
    let (_dir, path, lock) = lock();
    let (reply, sent) = mpsc::sync_channel(1);
    reply
        .send(Ok(Answer::AutoStarted(Err(SkipReason::DrawerOpen))))
        .unwrap();
    let (stamps, stamp) = counter();
    let (held, hold) = holder();
    let answer = settle(lock, sent, SOON, stamp, hold);
    assert_eq!(answer, Ok(Err(SkipReason::DrawerOpen)));
    assert!(held.lock().unwrap().is_none());
    assert_eq!(stamps.load(Ordering::SeqCst), 0);
    assert!(crate::housekeeping::lock::frees_soon(&path));
}

#[test]
fn a_job_dropped_unrun_lets_the_lock_go() {
    let (_dir, path, lock) = lock();
    let (reply, sent) = mpsc::sync_channel::<Result<Answer, Failure>>(1);
    drop(reply);
    let (_, stamp) = counter();
    let (held, hold) = holder();
    assert_eq!(
        settle(lock, sent, SOON, stamp, hold),
        Err(Failure::Unavailable)
    );
    assert!(held.lock().unwrap().is_none());
    assert!(crate::housekeeping::lock::frees_soon(&path));
}

#[test]
fn a_job_not_answered_in_time_keeps_the_lock_until_its_late_answer() {
    let (_dir, path, lock) = lock();
    let (reply, sent) = mpsc::sync_channel(1);
    let (stamps, stamp) = counter();
    let (held, hold) = holder();
    assert_eq!(
        settle(lock, sent, SOON, stamp, hold),
        Err(Failure::Unavailable)
    );
    let (lock, started) = held.lock().unwrap().take().unwrap();
    assert!(try_run_lock(&path).unwrap().is_none(), "it may still start");
    // The UI thread runs the job late, and it starts.
    reply.send(Ok(Answer::AutoStarted(Ok(run_id(9))))).unwrap();
    assert!(started());
    assert_eq!(stamps.load(Ordering::SeqCst), 1, "a late start is stamped");
    drop(lock);
}

#[test]
fn a_job_not_answered_in_time_and_then_dropped_began_nothing() {
    let (_dir, _path, lock) = lock();
    let (reply, sent) = mpsc::sync_channel::<Result<Answer, Failure>>(1);
    let (stamps, stamp) = counter();
    let (held, hold) = holder();
    assert_eq!(
        settle(lock, sent, SOON, stamp, hold),
        Err(Failure::Unavailable)
    );
    let (_lock, started) = held.lock().unwrap().take().unwrap();
    drop(reply);
    assert!(!started());
    assert_eq!(stamps.load(Ordering::SeqCst), 0);
}
