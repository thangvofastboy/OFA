#![allow(clippy::unwrap_used)]

use super::*;
use core::prelude::v1::test;

fn at(text: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(text)
        .unwrap()
        .with_timezone(&Utc)
}

#[test]
fn how_long_ago_uses_the_two_largest_units() {
    let now = at("2026-10-28T12:00:00Z");
    assert_eq!(ago(at("2026-10-28T11:55:30Z"), now), "4m");
    assert_eq!(ago(at("2026-10-28T09:20:00Z"), now), "2h 40m");
    assert_eq!(ago(at("2026-10-26T07:00:00Z"), now), "2d 5h");
    // A clock that moved back is not a negative time.
    assert_eq!(ago(at("2026-10-28T12:10:00Z"), now), "0m");
}

#[test]
fn a_card_lists_only_the_numbers_it_has() {
    let now = at("2026-10-28T12:00:00Z");
    assert_eq!(Stats::default().line(now), None);
    let stats = Stats {
        since: Some(at("2026-10-28T11:00:00Z")),
        spent_usd: Some(1.5),
        merged: 2,
    };
    assert_eq!(
        stats.line(now).as_deref(),
        Some("Started 1h 0m ago \u{b7} $1.50 today \u{b7} 2 merged this week")
    );
    let spent_nothing = Stats {
        spent_usd: Some(0.),
        merged: 1,
        ..Stats::default()
    };
    assert_eq!(
        spent_nothing.line(now).as_deref(),
        Some("1 merged this week")
    );
}
