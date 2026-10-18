use super::*;
use chrono::{DateTime, TimeZone, Utc};

fn minute(hour: u32) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 1, 5, hour, 0, 0).unwrap()
}

#[test]
fn a_scheduled_minute_is_claimed_once_across_connections() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ledger.sqlite3");
    let mut first = Store::open(&path).unwrap();
    let mut second = Store::open(&path).unwrap();
    assert!(
        first
            .claim_routine_fire("shop", "nightly", minute(2), FireOutcome::Due)
            .unwrap()
    );
    for outcome in [FireOutcome::Due, FireOutcome::CaughtUp] {
        assert!(
            !second
                .claim_routine_fire("shop", "nightly", minute(2), outcome)
                .unwrap()
        );
    }
    // Another routine or company, or another minute, is its own.
    assert!(
        second
            .claim_routine_fire("shop", "weekly", minute(2), FireOutcome::Due)
            .unwrap()
    );
    assert!(
        second
            .claim_routine_fire("lab", "nightly", minute(2), FireOutcome::Due)
            .unwrap()
    );
    assert!(
        second
            .claim_routine_fire("shop", "nightly", minute(3), FireOutcome::CaughtUp)
            .unwrap()
    );
}

#[test]
fn last_fires_are_per_routine_and_may_skip_manual_runs() {
    let dir = tempfile::tempdir().unwrap();
    let mut store = Store::open(&dir.path().join("ledger.sqlite3")).unwrap();
    for (routine, hour, outcome) in [
        ("nightly", 2, FireOutcome::Due),
        ("nightly", 4, FireOutcome::Manual),
        ("nightly", 1, FireOutcome::CaughtUp),
        ("weekly", 9, FireOutcome::Due),
    ] {
        store
            .claim_routine_fire("shop", routine, minute(hour), outcome)
            .unwrap();
    }
    store
        .claim_routine_fire("lab", "nightly", minute(5), FireOutcome::Due)
        .unwrap();
    let all = store.last_routine_fires("shop", false).unwrap();
    assert_eq!(
        all,
        [
            LastFire {
                routine: "nightly".into(),
                at: minute(4),
                outcome: FireOutcome::Manual,
            },
            LastFire {
                routine: "weekly".into(),
                at: minute(9),
                outcome: FireOutcome::Due,
            },
        ]
    );
    let scheduled = store.last_routine_fires("shop", true).unwrap();
    assert_eq!(scheduled[0].at, minute(2));
    assert_eq!(scheduled[0].outcome, FireOutcome::Due);
    assert!(
        store
            .last_routine_fires("nobody", false)
            .unwrap()
            .is_empty()
    );
}

#[test]
fn fire_outcomes_keep_their_stored_names() {
    for (outcome, stored) in [
        (FireOutcome::Due, "due"),
        (FireOutcome::CaughtUp, "caught_up"),
        (FireOutcome::Manual, "manual"),
    ] {
        assert_eq!(outcome.as_str(), stored);
        assert_eq!(FireOutcome::parse(stored), Some(outcome));
    }
    assert_eq!(FireOutcome::parse("later"), None);
}
