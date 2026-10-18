//! A routine's next run as a person reads it: the local time, and how far
//! away it is.
use crate::i18n::trf;
use chrono::{DateTime, TimeDelta, TimeZone};
use std::fmt::Display;

/// `Tue 2026-10-20 02:00 (in 7 h 12 min)`.
pub(crate) fn next_run<Tz: TimeZone>(next: &DateTime<Tz>, now: &DateTime<Tz>) -> String
where
    Tz::Offset: Display,
{
    format!(
        "{} ({})",
        next.format("%a %Y-%m-%d %H:%M"),
        relative(next.clone() - now.clone())
    )
}

/// How far ahead `delta` is, rounded up to the minute: `in 5 min`,
/// `in 3 h 20 min`, `in 2 d 4 h`.
pub(crate) fn relative(delta: TimeDelta) -> String {
    let seconds = delta.num_seconds().max(0);
    let minutes = (seconds + 59) / 60;
    let (days, hours, minutes) = (minutes / 1440, minutes / 60 % 24, minutes % 60);
    if days > 0 {
        trf("in {} d {} h", &[&days, &hours])
    } else if hours > 0 {
        trf("in {} h {} min", &[&hours, &minutes])
    } else {
        trf("in {} min", &[&minutes])
    }
}
