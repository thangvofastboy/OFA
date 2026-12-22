use super::*;
use crate::tasks::watch::LAUNCH_DEADLINE;
use crate::tasks::worker::InFlight;
use std::sync::atomic::Ordering;
use std::time::Duration;

#[test]
fn a_second_launch_waits_for_the_first() {
    let mut launches = InFlight::default();
    let start = Instant::now();
    assert!(launches.may_launch(start));
    let handed = launches.begin(start);
    assert!(!launches.may_launch(start + Duration::from_secs(1)));
    assert!(!handed.cancel.load(Ordering::Acquire));
    drop(handed);
    assert!(launches.may_launch(start + Duration::from_secs(2)));
}

#[test]
fn a_launch_past_the_deadline_is_cancelled() {
    let mut launches = InFlight::default();
    let start = Instant::now();
    let handed = launches.begin(start);
    assert!(!launches.may_launch(start + LAUNCH_DEADLINE - Duration::from_secs(1)));
    assert!(!handed.cancel.load(Ordering::Acquire));
    assert!(!launches.may_launch(start + LAUNCH_DEADLINE));
    assert!(handed.cancel.load(Ordering::Acquire));
}

#[test]
fn a_cancelled_launch_frees_the_slot_when_it_ends() {
    let mut launches = InFlight::default();
    let start = Instant::now();
    let handed = launches.begin(start);
    assert!(!launches.may_launch(start + LAUNCH_DEADLINE * 2));
    assert!(handed.cancel.load(Ordering::Acquire));
    // The cancelled launch's thread ends, dropping what it held.
    drop(handed);
    let later = start + LAUNCH_DEADLINE * 2 + Duration::from_secs(1);
    assert!(launches.may_launch(later));
    let next = launches.begin(later);
    assert!(!next.cancel.load(Ordering::Acquire));
}
