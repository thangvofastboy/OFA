use super::*;

const FAST: Duration = Duration::from_millis(16);

#[test]
fn a_recently_active_window_keeps_the_fast_pace() {
    let start = Instant::now();
    let mut pace = Pace::default();
    pace.note(start);
    assert_eq!(pace.extra_wait(FAST, start), Duration::ZERO);
    let almost = start + QUIET_AFTER - Duration::from_millis(1);
    assert_eq!(pace.extra_wait(FAST, almost), Duration::ZERO);
}

#[test]
fn a_quiet_window_backs_off_to_the_idle_tick() {
    let start = Instant::now();
    let mut pace = Pace::default();
    pace.note(start);
    let quiet = start + QUIET_AFTER;
    assert_eq!(pace.extra_wait(FAST, quiet), IDLE_TICK - FAST);
    // A window that never had activity is quiet too.
    assert_eq!(Pace::default().extra_wait(FAST, quiet), IDLE_TICK - FAST);
}

#[test]
fn new_activity_brings_the_fast_pace_back() {
    let start = Instant::now();
    let mut pace = Pace::default();
    pace.note(start);
    let later = start + QUIET_AFTER * 3;
    pace.note(later);
    assert_eq!(pace.extra_wait(FAST, later), Duration::ZERO);
}

#[test]
fn backing_off_never_ticks_faster_than_the_profile() {
    // A profile slower than the idle tick keeps its own pace.
    let slow = IDLE_TICK + Duration::from_millis(50);
    assert_eq!(
        Pace::default().extra_wait(slow, Instant::now()),
        Duration::ZERO
    );
}
