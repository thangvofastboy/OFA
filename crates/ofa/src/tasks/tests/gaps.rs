//! A grace runs only over sightings no further apart than the bound the
//! caller gives: a pass that came late, after a long pass, saw nothing in
//! between, so its timer starts again. A sleep the `Instant` does not count
//! is caught by the wall clock instead (see `sleep.rs`).
use super::watch::{ROOT, row, seen};
use super::*;
use crate::tasks::watch::{RUNNING_GRACE, STARTING_GRACE, Step, Timers, plan};
use herdr_client::protocol::AgentStatus::{Idle, Working};
use std::collections::HashMap;
use std::time::Duration;

/// The longest two sightings may be apart and still count as one.
const BOUND: Duration = Duration::from_secs(20);

/// One plan at `at` under root 1 with the bound.
fn bounded(
    open: &[Task],
    observed: &crate::tasks::watch::Observed,
    at: Instant,
    timers: &mut Timers,
) -> Vec<Step> {
    let known: HashMap<i64, TaskState> = open
        .iter()
        .map(|task| (task.id, task.state))
        .chain(ROOT.iter().copied())
        .collect();
    plan(open, &known, |_| false, observed, at, BOUND, timers)
}

/// Plans every `BOUND` from `from` until one ends a task; returns how long
/// after `from` that was. Panics if none does within `limit`.
fn ends_after(
    open: &[Task],
    observed: &crate::tasks::watch::Observed,
    from: Instant,
    limit: Duration,
    timers: &mut Timers,
) -> (Duration, Vec<Step>) {
    let mut elapsed = Duration::ZERO;
    while elapsed <= limit {
        elapsed += BOUND;
        let steps = bounded(open, observed, from + elapsed, timers);
        if !steps.is_empty() {
            return (elapsed, steps);
        }
    }
    panic!("nothing ended within {limit:?}");
}

#[test]
fn a_gap_in_sightings_starts_the_running_grace_again() {
    let open = [row(2, Some(1), TaskState::Running)];
    let idle = seen(&[("p2", Idle)]);
    let t0 = Instant::now();
    let mut timers = Timers::new();
    assert_eq!(bounded(&open, &idle, t0, &mut timers), []);
    // The next pass comes a grace and more than the bound later.
    let late = t0 + RUNNING_GRACE + BOUND + Duration::from_secs(1);
    assert_eq!(
        bounded(&open, &idle, late, &mut timers),
        [],
        "a gap is not a sighting"
    );
    // Seen idle at every pass from there, it ends a whole grace later.
    let (after, steps) = ends_after(&open, &idle, late, RUNNING_GRACE * 2, &mut timers);
    assert_eq!(steps, [Step::Unreported(2)]);
    assert!(after >= RUNNING_GRACE, "{after:?}");
    assert!(after < RUNNING_GRACE + BOUND, "{after:?}");
}

#[test]
fn a_gap_in_sightings_starts_the_starting_grace_again() {
    let open = [row(2, Some(1), TaskState::Starting)];
    let live = seen(&[("p2", Working)]);
    let t0 = Instant::now();
    let mut timers = Timers::new();
    assert_eq!(bounded(&open, &live, t0, &mut timers), []);
    let late = t0 + STARTING_GRACE + BOUND + Duration::from_secs(1);
    assert_eq!(bounded(&open, &live, late, &mut timers), []);
    let (after, steps) = ends_after(&open, &live, late, STARTING_GRACE * 2, &mut timers);
    assert_eq!(steps, [Step::Adopt(2)]);
    assert!(after >= STARTING_GRACE, "{after:?}");
}

#[test]
fn passes_steadily_further_apart_than_the_bound_never_end_a_task() {
    // A known limit: passes held up past the bound (a host stalling every
    // pass) restart the graces each time, so nothing ends until they come
    // closer again.
    let steady = BOUND + Duration::from_secs(5);
    for (state, observed) in [
        (TaskState::Running, seen(&[("p2", Idle)])),
        (TaskState::Starting, seen(&[("p2", Working)])),
    ] {
        let open = [row(2, Some(1), state)];
        let t0 = Instant::now();
        let mut timers = Timers::new();
        let mut at = t0;
        while at < t0 + STARTING_GRACE * 3 {
            assert_eq!(bounded(&open, &observed, at, &mut timers), [], "{state:?}");
            at += steady;
        }
    }
}
