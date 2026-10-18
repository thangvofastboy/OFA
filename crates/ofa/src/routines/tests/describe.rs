use super::*;
use chrono::TimeDelta;

#[test]
fn relative_times_round_up_to_the_minute() {
    assert_eq!(relative(TimeDelta::seconds(1)), "in 1 min");
    assert_eq!(relative(TimeDelta::seconds(-5)), "in 0 min");
    assert_eq!(relative(TimeDelta::minutes(59)), "in 59 min");
    assert_eq!(relative(TimeDelta::minutes(200)), "in 3 h 20 min");
    assert_eq!(relative(TimeDelta::hours(52)), "in 2 d 4 h");
}

#[test]
fn next_run_names_the_local_time() {
    let now = at(2026, 10, 19, 18, 48);
    let next = at(2026, 10, 20, 2, 0);
    assert_eq!(
        next_run(&next, &now),
        "Tue 2026-10-20 02:00 (in 7 h 12 min)"
    );
}
