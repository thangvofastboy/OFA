//! A self-contained five-field cron schedule: minute, hour, day of month,
//! month, and day of week, as Vixie cron reads them. Each field takes `*`,
//! numbers, lists (`1,15`), ranges (`1-5`), and steps (`*/15`, `0-30/10`);
//! months and weekdays also take English names (`JAN`, `MON-FRI`). Sunday
//! is 0 or 7. A schedule may instead be one of `@hourly`, `@daily`,
//! `@midnight`, `@weekly`, `@monthly`, `@yearly`, or `@annually`.
//!
//! As in Vixie cron, when both day fields are restricted a day matches
//! either; when one is `*`, the other alone decides.
//!
//! Times are wall-clock times in a time zone, so the search is DST-safe: a
//! minute a spring-forward skips never fires, and a minute a fall-back
//! repeats fires once, at its first occurrence. Searches are bounded.
use chrono::{DateTime, Datelike, Days, LocalResult, NaiveDate, NaiveDateTime, TimeZone, Timelike};
use std::fmt;

/// The longest schedule text accepted.
pub(crate) const MAX_TEXT: usize = 256;
/// Days a search looks through. Eight years and a day cover a February 29
/// across a century year that is not a leap year.
const SEARCH_DAYS: u64 = 366 * 8 + 1;

/// One of the five fields, for messages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    Minute,
    Hour,
    DayOfMonth,
    Month,
    DayOfWeek,
}

impl Field {
    const ALL: [Self; 5] = [
        Self::Minute,
        Self::Hour,
        Self::DayOfMonth,
        Self::Month,
        Self::DayOfWeek,
    ];

    fn bounds(self) -> (u32, u32) {
        match self {
            Self::Minute => (0, 59),
            Self::Hour => (0, 23),
            Self::DayOfMonth => (1, 31),
            Self::Month => (1, 12),
            // 7 is accepted as Sunday and folded onto 0.
            Self::DayOfWeek => (0, 7),
        }
    }

    fn names(self) -> &'static [&'static str] {
        match self {
            Self::Month => &[
                "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
            ],
            Self::DayOfWeek => &["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"],
            _ => &[],
        }
    }

    /// The value a name stands for: months count from 1, weekdays from 0.
    fn named(self, word: &str) -> Option<u32> {
        let index = self
            .names()
            .iter()
            .position(|name| name.eq_ignore_ascii_case(word))?;
        let index = u32::try_from(index).ok()?;
        Some(if self == Self::Month {
            index + 1
        } else {
            index
        })
    }
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Minute => "minute",
            Self::Hour => "hour",
            Self::DayOfMonth => "day of month",
            Self::Month => "month",
            Self::DayOfWeek => "day of week",
        })
    }
}

/// Why a schedule does not parse.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("The {field} field is empty")]
    Empty { field: Field },
    #[error(
        "A schedule has five fields (minute hour day-of-month month day-of-week); this one has {found}"
    )]
    FieldCount { found: usize },
    #[error("The schedule never runs, as on a day no month has")]
    Never,
    #[error("{value} is outside the {field} range {min}-{max}")]
    Range {
        field: Field,
        value: u32,
        min: u32,
        max: u32,
    },
    #[error(
        "{name:?} is not a schedule shorthand; use @hourly, @daily, @weekly, @monthly, or @yearly"
    )]
    Shorthand { name: String },
    #[error("The {field} field has a step of 0")]
    Step { field: Field },
    #[error("The schedule is longer than {limit} characters")]
    TooLong { limit: usize },
    #[error("{value:?} is not a valid {field}")]
    Value { field: Field, value: String },
    // keep-sorted end
}

/// A parsed schedule, keeping the text it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Schedule {
    text: String,
    minutes: u64,
    hours: u32,
    days: u32,
    months: u16,
    weekdays: u8,
    /// Whether each day field was written as `*`, which decides how the
    /// two combine.
    any_day: bool,
    any_weekday: bool,
}

impl Schedule {
    pub(crate) fn parse(text: &str) -> Result<Self, Error> {
        let trimmed = text.trim();
        if trimmed.chars().count() > MAX_TEXT {
            return Err(Error::TooLong { limit: MAX_TEXT });
        }
        let expanded = match trimmed.strip_prefix('@') {
            Some(name) => shorthand(name)?,
            None => trimmed,
        };
        let fields: Vec<&str> = expanded.split_whitespace().collect();
        let [minute, hour, day, month, weekday] = fields[..] else {
            return Err(Error::FieldCount {
                found: fields.len(),
            });
        };
        let words = [minute, hour, day, month, weekday];
        let mut bits = [0_u64; 5];
        for ((field, word), bits) in Field::ALL.into_iter().zip(words).zip(&mut bits) {
            *bits = parse_field(field, word)?;
        }
        // Sunday written as 7 is Sunday.
        let weekdays = (bits[4] | (bits[4] >> 7)) & 0x7f;
        let schedule = Self {
            text: trimmed.to_owned(),
            minutes: bits[0],
            hours: u32::try_from(bits[1]).unwrap_or(0),
            days: u32::try_from(bits[2]).unwrap_or(0),
            months: u16::try_from(bits[3]).unwrap_or(0),
            weekdays: u8::try_from(weekdays).unwrap_or(0),
            any_day: day.starts_with('*'),
            any_weekday: weekday.starts_with('*'),
        };
        if schedule.never() {
            return Err(Error::Never);
        }
        Ok(schedule)
    }

    /// The schedule as written, trimmed.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }

    /// Whether no day can ever match: a day of month no chosen month has,
    /// while the day of week does not widen it.
    fn never(&self) -> bool {
        if !(self.any_day || self.any_weekday) && self.weekdays != 0 {
            return false;
        }
        if !self.any_day && self.any_weekday {
            const LONGEST: [u32; 12] = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
            return !(1..=12).any(|month: u32| {
                self.months & (1 << month) != 0
                    && (1..=LONGEST[month as usize - 1]).any(|day| self.days & (1 << day) != 0)
            });
        }
        false
    }

    fn day_matches(&self, date: NaiveDate) -> bool {
        if self.months & (1 << date.month()) == 0 {
            return false;
        }
        let day = self.days & (1 << date.day()) != 0;
        let weekday = self.weekdays & (1 << date.weekday().num_days_from_sunday()) != 0;
        match (self.any_day, self.any_weekday) {
            (false, false) => day || weekday,
            (true, false) => weekday,
            (false, true) => day,
            (true, true) => true,
        }
    }

    fn hours(&self) -> impl DoubleEndedIterator<Item = u32> + '_ {
        (0..24).filter(|hour| self.hours & (1 << hour) != 0)
    }

    fn minutes(&self) -> impl DoubleEndedIterator<Item = u32> + '_ {
        (0..60).filter(|minute| self.minutes & (1 << minute) != 0)
    }

    /// The first time the schedule fires strictly after `after`, in `after`'s
    /// zone; `None` when it does not fire within the search bound.
    pub(crate) fn next_after<Tz: TimeZone>(&self, after: &DateTime<Tz>) -> Option<DateTime<Tz>> {
        let zone = after.timezone();
        let local = after.naive_local();
        let floor = minute_floor(local);
        let mut date = local.date();
        for _ in 0..SEARCH_DAYS {
            if self.day_matches(date) {
                for hour in self.hours() {
                    for minute in self.minutes() {
                        let naive = date.and_hms_opt(hour, minute, 0)?;
                        if naive < floor {
                            continue;
                        }
                        if let Some(at) = first_occurrence(&zone, &naive)
                            && at > *after
                        {
                            return Some(at);
                        }
                    }
                }
            }
            date = date.checked_add_days(Days::new(1))?;
        }
        None
    }

    /// The last time the schedule fires at or before `at`, in `at`'s zone;
    /// `None` when it did not fire within the search bound.
    pub(crate) fn last_at_or_before<Tz: TimeZone>(
        &self,
        at: &DateTime<Tz>,
    ) -> Option<DateTime<Tz>> {
        let zone = at.timezone();
        let local = at.naive_local();
        let mut date = local.date();
        for _ in 0..SEARCH_DAYS {
            if self.day_matches(date) {
                for hour in self.hours().rev() {
                    for minute in self.minutes().rev() {
                        let naive = date.and_hms_opt(hour, minute, 0)?;
                        if naive > local {
                            continue;
                        }
                        if let Some(found) = first_occurrence(&zone, &naive)
                            && found <= *at
                        {
                            return Some(found);
                        }
                    }
                }
            }
            date = date.checked_sub_days(Days::new(1))?;
        }
        None
    }
}

impl fmt::Display for Schedule {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// A wall-clock minute as an instant: a skipped one is none, a repeated one
/// its first occurrence, so it fires once.
fn first_occurrence<Tz: TimeZone>(zone: &Tz, naive: &NaiveDateTime) -> Option<DateTime<Tz>> {
    match zone.from_local_datetime(naive) {
        LocalResult::Single(at) => Some(at),
        LocalResult::Ambiguous(first, second) => Some(if first <= second { first } else { second }),
        LocalResult::None => None,
    }
}

fn minute_floor(local: NaiveDateTime) -> NaiveDateTime {
    local
        .with_second(0)
        .and_then(|time| time.with_nanosecond(0))
        .unwrap_or(local)
}

fn shorthand(name: &str) -> Result<&'static str, Error> {
    Ok(match name.to_ascii_lowercase().as_str() {
        "hourly" => "0 * * * *",
        "daily" | "midnight" => "0 0 * * *",
        "weekly" => "0 0 * * 0",
        "monthly" => "0 0 1 * *",
        "yearly" | "annually" => "0 0 1 1 *",
        _ => {
            return Err(Error::Shorthand {
                name: format!("@{name}"),
            });
        }
    })
}

/// A field's values as bits, bit `n` for value `n`.
fn parse_field(field: Field, word: &str) -> Result<u64, Error> {
    if word.is_empty() {
        return Err(Error::Empty { field });
    }
    let (min, max) = field.bounds();
    let mut bits = 0_u64;
    for item in word.split(',') {
        if item.is_empty() {
            return Err(Error::Empty { field });
        }
        let (range, step) = match item.split_once('/') {
            Some((range, step)) => {
                let step = step.parse::<u32>().map_err(|_| Error::Value {
                    field,
                    value: item.to_owned(),
                })?;
                if step == 0 {
                    return Err(Error::Step { field });
                }
                (range, Some(step))
            }
            None => (item, None),
        };
        let (start, end) = if range == "*" {
            (min, max)
        } else if let Some((start, end)) = range.split_once('-') {
            (value(field, start)?, value(field, end)?)
        } else {
            let start = value(field, range)?;
            // `5/15` runs from 5 to the end of the range.
            (start, if step.is_some() { max } else { start })
        };
        if start > end {
            return Err(Error::Value {
                field,
                value: item.to_owned(),
            });
        }
        let step = step.unwrap_or(1);
        let mut n = start;
        while n <= end {
            bits |= 1 << n;
            n += step;
        }
    }
    Ok(bits)
}

fn value(field: Field, word: &str) -> Result<u32, Error> {
    let (min, max) = field.bounds();
    let value = match word.parse::<u32>() {
        Ok(value) => value,
        Err(_) => field.named(word).ok_or_else(|| Error::Value {
            field,
            value: word.to_owned(),
        })?,
    };
    if !(min..=max).contains(&value) {
        return Err(Error::Range {
            field,
            value,
            min,
            max,
        });
    }
    Ok(value)
}
