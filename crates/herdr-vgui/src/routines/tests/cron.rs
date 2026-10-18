use super::*;
use crate::routines::cron::{Error, Field, MAX_TEXT};

#[test]
fn fields_take_lists_ranges_steps_and_names() {
    let every_quarter = schedule("*/15 * * * *");
    let start = at(2026, 1, 5, 10, 7);
    assert_eq!(
        every_quarter.next_after(&start),
        Some(at(2026, 1, 5, 10, 15))
    );
    let workdays = schedule("30 9 * JAN-dec mon-FRI");
    // 2026-01-09 is a Friday; the next workday is Monday the 12th.
    assert_eq!(
        workdays.next_after(&at(2026, 1, 9, 9, 30)),
        Some(at(2026, 1, 12, 9, 30))
    );
    let listed = schedule("0 8,12-14/2 * * *");
    assert_eq!(
        listed.next_after(&at(2026, 1, 5, 8, 0)),
        Some(at(2026, 1, 5, 12, 0))
    );
    assert_eq!(
        listed.next_after(&at(2026, 1, 5, 12, 0)),
        Some(at(2026, 1, 5, 14, 0))
    );
    // `5/20` runs from 5 to the end of the range.
    let offset = schedule("5/20 * * * *");
    assert_eq!(
        offset.next_after(&at(2026, 1, 5, 10, 25)),
        Some(at(2026, 1, 5, 10, 45))
    );
}

#[test]
fn sunday_is_zero_or_seven() {
    // 2026-01-04 is a Sunday.
    for text in ["0 0 * * 0", "0 0 * * 7", "0 0 * * SUN"] {
        assert_eq!(
            schedule(text).next_after(&at(2026, 1, 1, 0, 0)),
            Some(at(2026, 1, 4, 0, 0)),
            "{text}"
        );
    }
}

#[test]
fn restricted_day_fields_match_either() {
    // The 13th, or any Friday: 2026-02-06 is a Friday before the 13th.
    let either = schedule("0 0 13 * 5");
    assert_eq!(
        either.next_after(&at(2026, 2, 1, 0, 0)),
        Some(at(2026, 2, 6, 0, 0))
    );
    assert_eq!(
        either.next_after(&at(2026, 2, 6, 0, 0)),
        Some(at(2026, 2, 13, 0, 0))
    );
    // A `*` day of month leaves the weekday alone to decide.
    let fridays = schedule("0 0 * * 5");
    assert_eq!(
        fridays.next_after(&at(2026, 2, 6, 0, 0)),
        Some(at(2026, 2, 13, 0, 0))
    );
}

#[test]
fn shorthands_expand() {
    assert_eq!(
        schedule("@daily").next_after(&at(2026, 1, 5, 10, 0)),
        Some(at(2026, 1, 6, 0, 0))
    );
    assert_eq!(
        schedule("@hourly").next_after(&at(2026, 1, 5, 10, 0)),
        Some(at(2026, 1, 5, 11, 0))
    );
    assert_eq!(
        schedule("@monthly").next_after(&at(2026, 1, 5, 10, 0)),
        Some(at(2026, 2, 1, 0, 0))
    );
    assert_eq!(schedule(" @YEARLY ").text(), "@YEARLY");
}

#[test]
fn next_is_strictly_after_and_ignores_seconds() {
    let hourly = schedule("0 * * * *");
    let start = at(2026, 1, 5, 10, 0);
    assert_eq!(hourly.next_after(&start), Some(at(2026, 1, 5, 11, 0)));
    let later = start + chrono::TimeDelta::seconds(30);
    assert_eq!(hourly.next_after(&later), Some(at(2026, 1, 5, 11, 0)));
    assert_eq!(hourly.last_at_or_before(&later), Some(start));
    assert_eq!(hourly.last_at_or_before(&start), Some(start));
}

#[test]
fn february_29_is_found_years_ahead() {
    let leap = schedule("0 0 29 2 *");
    assert_eq!(
        leap.next_after(&at(2026, 3, 1, 0, 0)),
        Some(at(2028, 2, 29, 0, 0))
    );
    assert_eq!(
        leap.last_at_or_before(&at(2026, 3, 1, 0, 0)),
        Some(at(2024, 2, 29, 0, 0))
    );
}

#[test]
fn a_minute_spring_forward_skips_never_fires() {
    // 02:30 does not exist on 2026-03-08 in this zone.
    let half_past_two = schedule("30 2 * * *");
    assert_eq!(
        half_past_two.next_after(&at(2026, 3, 7, 3, 0)),
        Some(at(2026, 3, 9, 2, 30))
    );
    assert_eq!(
        half_past_two.last_at_or_before(&at(2026, 3, 8, 23, 0)),
        Some(at(2026, 3, 7, 2, 30))
    );
    // Every minute of the day still steps over the gap.
    let every = schedule("* * * * *");
    let before = at(2026, 3, 8, 1, 59);
    assert_eq!(every.next_after(&before), Some(at(2026, 3, 8, 3, 0)));
    assert_eq!(
        every.next_after(&before).unwrap() - before,
        chrono::TimeDelta::minutes(1)
    );
}

#[test]
fn a_minute_fall_back_repeats_fires_once() {
    let half_past_one = schedule("30 1 * * *");
    let first = at(2026, 11, 1, 1, 30);
    assert_eq!(first.with_timezone(&Utc), utc(2026, 11, 1, 5, 30));
    assert_eq!(
        half_past_one.next_after(&at(2026, 10, 31, 12, 0)),
        Some(first)
    );
    // From the first 01:30, and from inside the repeated hour, the next
    // run is the next day's.
    assert_eq!(
        half_past_one.next_after(&first),
        Some(at(2026, 11, 2, 1, 30))
    );
    let repeated = Dst.from_utc_datetime(&utc(2026, 11, 1, 6, 15).naive_utc());
    assert_eq!(repeated.naive_local(), naive(2026, 11, 1, 1, 15));
    assert_eq!(
        half_past_one.next_after(&repeated),
        Some(at(2026, 11, 2, 1, 30))
    );
    // And looking back from the repeated hour finds the first occurrence.
    let second = Dst.from_utc_datetime(&utc(2026, 11, 1, 6, 45).naive_utc());
    assert_eq!(half_past_one.last_at_or_before(&second), Some(first));
}

#[test]
fn malformed_schedules_are_refused() {
    let cases: &[(&str, Error)] = &[
        ("* * * *", Error::FieldCount { found: 4 }),
        ("* * * * * *", Error::FieldCount { found: 6 }),
        ("", Error::FieldCount { found: 0 }),
        (
            "60 * * * *",
            Error::Range {
                field: Field::Minute,
                value: 60,
                min: 0,
                max: 59,
            },
        ),
        (
            "* 24 * * *",
            Error::Range {
                field: Field::Hour,
                value: 24,
                min: 0,
                max: 23,
            },
        ),
        (
            "* * 0 * *",
            Error::Range {
                field: Field::DayOfMonth,
                value: 0,
                min: 1,
                max: 31,
            },
        ),
        (
            "*/0 * * * *",
            Error::Step {
                field: Field::Minute,
            },
        ),
        (
            "* * * FOO *",
            Error::Value {
                field: Field::Month,
                value: "FOO".into(),
            },
        ),
        (
            "5-1 * * * *",
            Error::Value {
                field: Field::Minute,
                value: "5-1".into(),
            },
        ),
        (
            "1,,2 * * * *",
            Error::Empty {
                field: Field::Minute,
            },
        ),
        ("0 0 30 2 *", Error::Never),
        ("0 0 31 4,6 *", Error::Never),
        (
            "@sometimes",
            Error::Shorthand {
                name: "@sometimes".into(),
            },
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(Schedule::parse(text).as_ref(), Err(expected), "{text}");
    }
    let long = format!("0 0 * * {}", "1,".repeat(200));
    assert_eq!(
        Schedule::parse(&long),
        Err(Error::TooLong { limit: MAX_TEXT })
    );
    // A restricted weekday widens an impossible day of month.
    assert!(Schedule::parse("0 0 30 2 1").is_ok());
}

#[test]
fn errors_read_as_sentences() {
    assert_eq!(
        Schedule::parse("61 * * * *").unwrap_err().to_string(),
        "61 is outside the minute range 0-59"
    );
}
