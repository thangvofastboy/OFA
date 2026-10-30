use super::*;
use core::prelude::v1::test;
use std::time::Duration;

#[test]
fn the_time_left_reads_in_hours_and_minutes() {
    let at = |seconds| countdown(Duration::from_secs(seconds));
    assert_eq!(at(30), "<1m");
    assert_eq!(at(60), "1m");
    assert_eq!(at(61), "2m");
    assert_eq!(at(45 * 60), "45m");
    assert_eq!(at(3600), "1h");
    assert_eq!(at(3600 + 20 * 60), "1h 20m");
}
