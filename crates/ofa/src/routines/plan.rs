//! When routines come due, as pure functions of their schedules, the time
//! last checked, and the clock, so the scheduler's choices are tested
//! without a timer, a window, or a ledger.
use crate::company::{CatchUp, Routine};
use chrono::{DateTime, TimeZone, Utc};
use std::collections::HashMap;

/// A routine due at one scheduled minute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Slot {
    pub(crate) routine: String,
    /// The scheduled minute, which `routine_fires` keys the fire by.
    pub(crate) at: DateTime<Utc>,
    /// Due because it was missed while the app was closed.
    pub(crate) catch_up: bool,
}

/// Each enabled routine with a scheduled minute in `(checked, now]`, once,
/// at its latest such minute: a machine that slept through several runs
/// offers one.
pub(crate) fn due<Tz: TimeZone>(
    routines: &[Routine],
    checked: &DateTime<Tz>,
    now: &DateTime<Tz>,
) -> Vec<Slot> {
    if now <= checked {
        return Vec::new();
    }
    routines
        .iter()
        .filter(|routine| routine.enabled)
        .filter_map(|routine| {
            let at = routine.cron.last_at_or_before(now)?;
            (at > *checked).then(|| Slot {
                routine: routine.name.clone(),
                at: at.with_timezone(&Utc),
                catch_up: false,
            })
        })
        .collect()
}

/// The routines that catch up once when the app opens at `now`: enabled,
/// with `catch_up = "once"`, and a scheduled minute after their last
/// recorded fire. One that never fired has nothing to catch up.
pub(crate) fn catch_up<Tz: TimeZone>(
    routines: &[Routine],
    last: &HashMap<String, DateTime<Utc>>,
    now: &DateTime<Tz>,
) -> Vec<Slot> {
    routines
        .iter()
        .filter(|routine| routine.enabled && routine.catch_up == CatchUp::Once)
        .filter_map(|routine| {
            let fired = last.get(&routine.name)?;
            let at = routine.cron.last_at_or_before(now)?.with_timezone(&Utc);
            (at > *fired).then(|| Slot {
                routine: routine.name.clone(),
                at,
                catch_up: true,
            })
        })
        .collect()
}

/// The soonest minute after `now` at which an enabled routine comes due.
pub(crate) fn next_due<Tz: TimeZone>(
    routines: &[Routine],
    now: &DateTime<Tz>,
) -> Option<DateTime<Utc>> {
    routines
        .iter()
        .filter(|routine| routine.enabled)
        .filter_map(|routine| routine.cron.next_after(now))
        .map(|at| at.with_timezone(&Utc))
        .min()
}
