use super::*;
use crate::{company::CatchUp, routines::plan};
use std::collections::HashMap;

#[test]
fn due_offers_each_enabled_routine_once_at_its_latest_minute() {
    let mut off = routine("off", "* * * * *");
    off.enabled = false;
    let routines = [
        routine("nightly", "0 2 * * *"),
        routine("quarter", "*/15 * * * *"),
        off,
    ];
    // Asleep from 01:50 to 02:40: two quarters passed, one is offered.
    let due = plan::due(&routines, &at(2026, 1, 5, 1, 50), &at(2026, 1, 5, 2, 40));
    assert_eq!(
        due,
        [
            plan::Slot {
                routine: "nightly".into(),
                at: at(2026, 1, 5, 2, 0).with_timezone(&Utc),
                catch_up: false,
            },
            plan::Slot {
                routine: "quarter".into(),
                at: at(2026, 1, 5, 2, 30).with_timezone(&Utc),
                catch_up: false,
            },
        ]
    );
    // The interval is half open: a minute checked already is not offered.
    assert!(plan::due(&routines, &at(2026, 1, 5, 2, 30), &at(2026, 1, 5, 2, 44)).is_empty());
    assert!(plan::due(&routines, &at(2026, 1, 5, 2, 30), &at(2026, 1, 5, 2, 30)).is_empty());
}

#[test]
fn catch_up_fires_once_for_runs_missed_since_the_last_fire() {
    let mut nightly = routine("nightly", "0 2 * * *");
    nightly.catch_up = CatchUp::Once;
    let skipped = routine("skipped", "0 2 * * *");
    let mut never = routine("never", "0 2 * * *");
    never.catch_up = CatchUp::Once;
    let routines = [nightly, skipped, never];
    let last = HashMap::from([
        ("nightly".to_owned(), utc(2026, 1, 2, 7, 0)),
        ("skipped".to_owned(), utc(2026, 1, 2, 7, 0)),
    ]);
    // Closed for three nights: one catch-up, at the latest missed minute.
    let slots = plan::catch_up(&routines, &last, &at(2026, 1, 5, 9, 0));
    assert_eq!(
        slots,
        [plan::Slot {
            routine: "nightly".into(),
            at: at(2026, 1, 5, 2, 0).with_timezone(&Utc),
            catch_up: true,
        }]
    );
    // Once that minute is recorded, opening again catches nothing up.
    let last = HashMap::from([("nightly".to_owned(), slots[0].at)]);
    assert!(plan::catch_up(&routines, &last, &at(2026, 1, 5, 9, 30)).is_empty());
}

#[test]
fn next_due_is_the_soonest_enabled_routine() {
    let mut off = routine("off", "* * * * *");
    off.enabled = false;
    let routines = [
        routine("nightly", "0 2 * * *"),
        routine("noon", "0 12 * * *"),
        off,
    ];
    assert_eq!(
        plan::next_due(&routines, &at(2026, 1, 5, 9, 0)),
        Some(at(2026, 1, 5, 12, 0).with_timezone(&Utc))
    );
    assert_eq!(plan::next_due(&routines[2..], &at(2026, 1, 5, 9, 0)), None);
}
