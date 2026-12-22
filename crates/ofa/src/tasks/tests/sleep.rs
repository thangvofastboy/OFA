//! A machine that slept: `Instant` does not count a suspend everywhere
//! (Linux's monotonic clock stops), so the wall clock tells it. A pass whose
//! wall clock moved on more than its `Instant` plus the gap bound starts
//! every grace again.
use super::*;
use crate::tasks::watch::{RUNNING_GRACE, Watcher, slept};
use herdr_client::protocol::AgentStatus::Idle;
use std::time::{Duration, SystemTime};

const BOUND: Duration = Duration::from_secs(20);

#[test]
fn a_wall_clock_far_ahead_of_the_instant_is_a_sleep() {
    let t0 = Instant::now();
    let w0 = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
    let ten = Duration::from_secs(10);
    let at = |instant: Duration, wall: Duration| (t0 + instant, w0 + wall);
    assert!(!slept((t0, w0), at(ten, ten), BOUND));
    assert!(
        !slept((t0, w0), at(ten, ten + BOUND), BOUND),
        "at the bound"
    );
    let over = ten + BOUND + Duration::from_secs(1);
    assert!(slept((t0, w0), at(ten, over), BOUND));
    // A clock set back is no sleep, and no bound overflows.
    assert!(!slept(
        (t0, w0),
        (t0 + ten, w0 - Duration::from_secs(3600)),
        BOUND
    ));
    assert!(!slept((t0, w0), at(ten, over), Duration::MAX));
}

#[test]
fn a_pass_after_a_sleep_starts_the_graces_again() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("code", "a")).unwrap();
    let idle = agents(&[("p1", Idle), ("p2", Idle)]);
    let mut watcher = Watcher::default();
    let t0 = Instant::now();
    let w0 = SystemTime::now();
    let hour = Duration::from_secs(3600);
    let mut tick = |after: Duration, wall: Duration| {
        fixture
            .with(|env| {
                watcher.tick(
                    env,
                    &mut fixture.store(),
                    &idle,
                    (t0 + after, w0 + wall),
                    BOUND,
                    false,
                )
            })
            .unwrap();
    };
    tick(Duration::ZERO, Duration::ZERO);
    // Ten seconds of `Instant`, an hour and ten of wall clock: it slept.
    let ten = Duration::from_secs(10);
    tick(ten, hour + ten);
    // Passes every 10 s from there; the grace counts from the sleep.
    let mut after = ten;
    while after < RUNNING_GRACE {
        after += ten;
        tick(after, hour + after);
    }
    assert_eq!(state(&fixture, 2), TaskState::Running);
    tick(ten + RUNNING_GRACE, hour + ten + RUNNING_GRACE);
    assert_eq!(state(&fixture, 2), TaskState::FinishedUnreported);
}
