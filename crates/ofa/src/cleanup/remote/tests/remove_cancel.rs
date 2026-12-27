//! A removal stopped part way, through the batch runner and the real
//! script: what was answered stays, the item it had started may be partly
//! removed, and the rest is unconfirmed, never reported as not started.
use super::docker_fake::Sandbox;
use super::remove_fake::{cache, item, local_runner, slow_rm};
use super::*;
use removal_mod::{Removed, remove_with};
use std::{
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};

/// npm's cache, quick to remove, and yarn's, whose `rm` is slow.
fn caches(sandbox: &Sandbox) -> (RemoteItem, RemoteItem, std::path::PathBuf) {
    let yarn = sandbox.home.join(".cache/yarn");
    let npm = sandbox.home.join(".npm/_cacache");
    cache(&yarn);
    cache(&npm);
    (item(&npm, "npm", 6), item(&yarn, "yarn", 4), npm)
}

#[test]
fn a_cancel_keeps_the_answers_and_leaves_the_rest() {
    let sandbox = Sandbox::new();
    let (npm_item, yarn_item, npm) = caches(&sandbox);
    let tools = slow_rm(&sandbox, "yarn");
    let mut runner = local_runner(&sandbox, &tools);
    let cancelled = AtomicBool::new(false);
    let started = Instant::now();
    let removal = thread::scope(|scope| {
        scope.spawn(|| {
            thread::sleep(Duration::from_secs(1));
            cancelled.store(true, Ordering::Relaxed);
        });
        remove_with(
            &mut runner,
            &[] as &[&str],
            Pins {
                device_id: Some(&test_id()),
                docker: None,
            },
            &[yarn_item, npm_item],
            Trigger::User,
            Duration::from_secs(60),
            &cancelled,
        )
    });
    assert!(started.elapsed() < Duration::from_secs(15));
    assert!(
        matches!(removal.stopped, Some(Error::Cancelled)),
        "{:?}",
        removal.stopped
    );
    assert_eq!(removal.results, [Removed::Partly, Removed::Unconfirmed]);
    assert!(npm.join("sub/blob").exists());
}

#[test]
fn the_deadline_keeps_what_was_removed() {
    let sandbox = Sandbox::new();
    let (npm_item, yarn_item, npm) = caches(&sandbox);
    let tools = slow_rm(&sandbox, "yarn");
    let mut runner = local_runner(&sandbox, &tools);
    let started = Instant::now();
    let removal = remove_with(
        &mut runner,
        &[] as &[&str],
        Pins {
            device_id: Some(&test_id()),
            docker: None,
        },
        &[npm_item, yarn_item],
        Trigger::User,
        Duration::from_secs(1),
        &AtomicBool::new(false),
    );
    assert!(started.elapsed() < Duration::from_secs(15));
    assert!(
        matches!(removal.stopped, Some(Error::TimedOut)),
        "{:?}",
        removal.stopped
    );
    assert_eq!(removal.results, [Removed::Done { kib: 6 }, Removed::Partly]);
    assert!(!npm.exists());
}
