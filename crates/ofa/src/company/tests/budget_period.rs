//! When each budget period begins.
use super::*;
use chrono::{FixedOffset, TimeZone, Utc};

#[test]
fn periods_start_at_local_midnight() {
    let zone = FixedOffset::east_opt(7 * 3600).unwrap();
    // Thursday 2026-10-15, 01:30 at UTC+7, which is still the 14th in UTC.
    let now = zone.with_ymd_and_hms(2026, 10, 15, 1, 30, 0).unwrap();
    let local = |y, m, d| {
        zone.with_ymd_and_hms(y, m, d, 0, 0, 0)
            .unwrap()
            .with_timezone(&Utc)
    };
    assert_eq!(period_start(BudgetPeriod::Day, &now), local(2026, 10, 15));
    assert_eq!(period_start(BudgetPeriod::Week, &now), local(2026, 10, 12));
    assert_eq!(period_start(BudgetPeriod::Month, &now), local(2026, 10, 1));
}

#[test]
fn a_week_starts_on_monday_even_across_months() {
    let now = Utc.with_ymd_and_hms(2026, 10, 1, 12, 0, 0).unwrap();
    assert_eq!(
        period_start(BudgetPeriod::Week, &now),
        Utc.with_ymd_and_hms(2026, 9, 28, 0, 0, 0).unwrap()
    );
    let monday = Utc.with_ymd_and_hms(2026, 9, 28, 0, 0, 0).unwrap();
    assert_eq!(period_start(BudgetPeriod::Week, &monday), monday);
}

#[test]
fn the_period_holds_now() {
    let now = Utc.with_ymd_and_hms(2026, 12, 31, 23, 59, 59).unwrap();
    for period in BudgetPeriod::ALL {
        let start = period_start(period, &now);
        assert!(start <= now);
        assert!(now - start < chrono::Duration::days(31));
    }
}

#[test]
fn the_oldest_open_period_is_this_weeks_monday_when_the_week_began_last_month() {
    // Wednesday 2027-12-01: the week began on Monday 2027-11-29.
    let now = Utc.with_ymd_and_hms(2027, 12, 1, 12, 0, 0).unwrap();
    assert_eq!(
        oldest_open_period_start(&now),
        Utc.with_ymd_and_hms(2027, 11, 29, 0, 0, 0).unwrap()
    );
    // Mid-month, the month began first.
    let now = Utc.with_ymd_and_hms(2027, 12, 16, 12, 0, 0).unwrap();
    assert_eq!(
        oldest_open_period_start(&now),
        Utc.with_ymd_and_hms(2027, 12, 1, 0, 0, 0).unwrap()
    );
    for period in BudgetPeriod::ALL {
        assert!(oldest_open_period_start(&now) <= period_start(period, &now));
    }
}
