//! When a scheduled clean up is due: off without an interval, never during
//! the startup grace, the first run right after it, then once per interval,
//! with no catch-up for missed ones and a stamp from the future counting as
//! due. The grace is measured on the monotonic clock since launch, so a
//! wall clock set back or forward does not move it.
use super::*;
use crate::housekeeping::schedule::{Due, STARTUP_GRACE, due};
use chrono::Duration;

/// How long the app has run: an hour, well past the grace.
fn launched() -> std::time::Duration {
    std::time::Duration::from_secs(60 * 60)
}

fn grace() -> Duration {
    Duration::from_std(STARTUP_GRACE).unwrap()
}

fn daily() -> Option<Duration> {
    Some(Duration::hours(24))
}

#[test]
fn no_interval_is_off() {
    assert_eq!(due(at(0), None, None, launched()), Due::Off);
    assert_eq!(due(at(0), Some(at(-10_000)), None, launched()), Due::Off);
}

#[test]
fn nothing_runs_during_the_startup_grace() {
    let end = at(0) + grace();
    assert_eq!(
        due(at(0), None, daily(), std::time::Duration::ZERO),
        Due::Grace(end)
    );
    let one_second = std::time::Duration::from_secs(1);
    let just_before = STARTUP_GRACE - one_second;
    let now = at(0) + Duration::from_std(just_before).unwrap();
    assert_eq!(due(now, None, daily(), just_before), Due::Grace(end));
    // Even a long overdue job waits it out.
    assert_eq!(
        due(now, Some(at(-100_000)), daily(), just_before),
        Due::Grace(end)
    );
}

#[test]
fn a_job_never_run_is_due_once_the_grace_is_over() {
    assert_eq!(due(at(0), None, daily(), STARTUP_GRACE), Due::Now);
}

#[test]
fn a_wall_clock_change_does_not_move_the_grace() {
    let five_minutes = std::time::Duration::from_secs(5 * 60);
    // Set back a day after launch: the grace still ends five minutes on.
    let set_back = at(-24 * 60);
    assert_eq!(
        due(set_back, None, daily(), five_minutes),
        Due::Grace(set_back + Duration::minutes(5))
    );
    // Set forward a day: still five minutes to wait.
    let forward = at(24 * 60);
    assert_eq!(
        due(forward, None, daily(), five_minutes),
        Due::Grace(forward + Duration::minutes(5))
    );
    // Run past the grace, a clock set back does not bring it back.
    assert_eq!(due(set_back, None, daily(), STARTUP_GRACE), Due::Now);
}

#[test]
fn the_interval_boundary_is_due_at_and_not_before() {
    let last = at(-24 * 60);
    let next = last + Duration::hours(24);
    assert_eq!(
        due(next - Duration::seconds(1), Some(last), daily(), launched()),
        Due::NotYet(next)
    );
    assert_eq!(due(next, Some(last), daily(), launched()), Due::Now);
}

#[test]
fn missed_intervals_give_one_run_not_a_catch_up() {
    // A week without the app: due once, and once stamped, not again.
    let last = at(-7 * 24 * 60);
    assert_eq!(due(at(0), Some(last), daily(), launched()), Due::Now);
    assert_eq!(
        due(at(0), Some(at(0)), daily(), launched()),
        Due::NotYet(at(0) + Duration::hours(24))
    );
}

#[test]
fn a_stamp_more_than_a_day_ahead_counts_as_due() {
    // A clock set back after a run: never wait for a stamp from the future.
    let ahead = at(0) + Duration::hours(25);
    assert_eq!(due(at(0), Some(ahead), daily(), launched()), Due::Now);
    // Less than a day ahead is an ordinary not yet.
    let close = at(0) + Duration::hours(23);
    assert_eq!(
        due(at(0), Some(close), daily(), launched()),
        Due::NotYet(close + Duration::hours(24))
    );
}
