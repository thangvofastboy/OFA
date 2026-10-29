//! Tests of routines: schedules, what comes due, and what a dialog starts
//! with. Times use [`Dst`], a zone with US-style daylight saving in 2026,
//! so DST behavior is tested whatever the machine's own zone.
use super::*;
use chrono::{DateTime, FixedOffset, LocalResult, NaiveDate, NaiveDateTime, TimeZone, Utc};

mod assign;
mod cron;
mod describe;
mod digest;
mod plan;
mod prefill;

/// UTC-5, or UTC-4 from 2026-03-08 02:00 to 2026-11-01 02:00 local time.
#[derive(Clone, Copy, Debug)]
pub(super) struct Dst;

const HOUR: i32 = 3600;

fn standard() -> FixedOffset {
    FixedOffset::west_opt(5 * HOUR).unwrap()
}

fn daylight() -> FixedOffset {
    FixedOffset::west_opt(4 * HOUR).unwrap()
}

fn naive(y: i32, m: u32, d: u32, h: u32, min: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .and_hms_opt(h, min, 0)
        .unwrap()
}

impl TimeZone for Dst {
    type Offset = FixedOffset;

    fn from_offset(_: &FixedOffset) -> Self {
        Self
    }

    fn offset_from_local_date(&self, local: &NaiveDate) -> LocalResult<FixedOffset> {
        self.offset_from_local_datetime(&local.and_hms_opt(12, 0, 0).unwrap())
    }

    fn offset_from_local_datetime(&self, local: &NaiveDateTime) -> LocalResult<FixedOffset> {
        let spring = naive(2026, 3, 8, 2, 0);
        let fall = naive(2026, 11, 1, 1, 0);
        if (spring..naive(2026, 3, 8, 3, 0)).contains(local) {
            LocalResult::None
        } else if (fall..naive(2026, 11, 1, 2, 0)).contains(local) {
            LocalResult::Ambiguous(daylight(), standard())
        } else if (naive(2026, 3, 8, 3, 0)..fall).contains(local) {
            LocalResult::Single(daylight())
        } else {
            LocalResult::Single(standard())
        }
    }

    fn offset_from_utc_date(&self, utc: &NaiveDate) -> FixedOffset {
        self.offset_from_utc_datetime(&utc.and_hms_opt(12, 0, 0).unwrap())
    }

    fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> FixedOffset {
        if (naive(2026, 3, 8, 7, 0)..naive(2026, 11, 1, 6, 0)).contains(utc) {
            daylight()
        } else {
            standard()
        }
    }
}

/// A wall-clock time in [`Dst`]; the first occurrence of a repeated one.
pub(super) fn at(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Dst> {
    Dst.from_local_datetime(&naive(y, m, d, h, min))
        .earliest()
        .unwrap()
}

pub(super) fn utc(y: i32, m: u32, d: u32, h: u32, min: u32) -> DateTime<Utc> {
    Utc.from_utc_datetime(&naive(y, m, d, h, min))
}

pub(super) fn schedule(text: &str) -> Schedule {
    Schedule::parse(text).unwrap()
}

/// A company routine as a test sets it up.
pub(super) fn routine(name: &str, cron: &str) -> crate::company::Routine {
    crate::company::Routine {
        action: crate::company::RoutineAction::Dispatch,
        catch_up: crate::company::CatchUp::Skip,
        cron: schedule(cron),
        enabled: true,
        name: name.to_owned(),
        template: crate::company::DispatchTemplate::default(),
    }
}
