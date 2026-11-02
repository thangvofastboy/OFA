//! `[theme_schedule]`: the light side of a `light:…,dark:…` theme by day and
//! the dark side by night, at times of the user's choosing, in place of the
//! system appearance. Both times are local, written `"HH:MM"`.
use serde::{Deserialize, Deserializer};
use std::sync::atomic::{AtomicU32, Ordering};

/// Minutes after midnight.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct TimeOfDay(u16);

impl TimeOfDay {
    /// `"HH:MM"` on a 24-hour clock.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (hours, minutes) = text.trim().split_once(':')?;
        let digits = |part: &str| part.len() == 2 && part.bytes().all(|byte| byte.is_ascii_digit());
        if !digits(hours) || !digits(minutes) {
            return None;
        }
        let (hours, minutes) = (hours.parse::<u16>().ok()?, minutes.parse::<u16>().ok()?);
        (hours < 24 && minutes < 60).then_some(Self(hours * 60 + minutes))
    }
}

impl std::fmt::Display for TimeOfDay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:02}:{:02}", self.0 / 60, self.0 % 60)
    }
}

impl<'de> Deserialize<'de> for TimeOfDay {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).ok_or_else(|| {
            serde::de::Error::custom(format!("{text:?} is not a time like \"07:30\""))
        })
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct ThemeSchedule {
    /// When the light side starts.
    pub light: Option<TimeOfDay>,
    /// When the dark side starts.
    pub dark: Option<TimeOfDay>,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("theme_schedule needs both light and dark times, or neither")]
    Half,
    #[error("theme_schedule.light and theme_schedule.dark must differ")]
    Same,
}

impl ThemeSchedule {
    pub(super) fn validate(&self) -> Result<(), Error> {
        match (self.light, self.dark) {
            (None, None) => Ok(()),
            (Some(light), Some(dark)) if light == dark => Err(Error::Same),
            (Some(_), Some(_)) => Ok(()),
            _ => Err(Error::Half),
        }
    }

    /// Whether the light side shows at `now`, or `None` when no schedule is
    /// set and the system appearance decides.
    /// The schedule typed as `"07:00-19:00"`, light first; empty is none.
    pub(crate) fn parse_range(text: &str) -> Option<Self> {
        let text = text.trim();
        if text.is_empty() {
            return Some(Self::default());
        }
        let (light, dark) = text.split_once('-')?;
        let schedule = Self {
            light: Some(TimeOfDay::parse(light)?),
            dark: Some(TimeOfDay::parse(dark)?),
        };
        schedule.validate().ok().map(|()| schedule)
    }

    /// The `[theme_schedule]` table the file writes, or none for no schedule.
    pub(super) fn table(&self) -> Option<toml_edit::Table> {
        let (light, dark) = (self.light?, self.dark?);
        let mut table = toml_edit::Table::new();
        table.insert("light", toml_edit::value(light.to_string()));
        table.insert("dark", toml_edit::value(dark.to_string()));
        Some(table)
    }

    /// The schedule as `parse_range` reads it.
    pub(crate) fn range_text(&self) -> String {
        match (self.light, self.dark) {
            (Some(light), Some(dark)) => format!("{light}-{dark}"),
            _ => String::new(),
        }
    }

    pub(crate) fn light_at(&self, now: TimeOfDay) -> Option<bool> {
        let (light, dark) = (self.light?, self.dark?);
        Some(if light < dark {
            (light..dark).contains(&now)
        } else {
            // Light past midnight, such as 22:00 to 06:00 for night owls.
            now >= light || now < dark
        })
    }
}

/// The loaded schedule, packed as light and dark minutes plus one, so zero
/// means none. The appearance is read from many places that hold no config.
static ACTIVE: AtomicU32 = AtomicU32::new(0);

/// Makes `schedule` the one the appearance follows. Called where a loaded
/// config takes effect, not by parsing, so reading a file has no effect.
pub(crate) fn set(schedule: ThemeSchedule) {
    let packed = match (schedule.light, schedule.dark) {
        (Some(light), Some(dark)) => (u32::from(light.0) + 1) << 16 | (u32::from(dark.0) + 1),
        _ => 0,
    };
    ACTIVE.store(packed, Ordering::Relaxed);
}

fn active() -> ThemeSchedule {
    let packed = ACTIVE.load(Ordering::Relaxed);
    let minutes = |value: u32| (value != 0).then(|| TimeOfDay((value - 1) as u16));
    ThemeSchedule {
        light: minutes(packed >> 16),
        dark: minutes(packed & 0xffff),
    }
}

/// Whether the light side shows now by the loaded schedule, or `None` to
/// follow the system.
pub(crate) fn light_now() -> Option<bool> {
    let schedule = active();
    schedule.light?;
    use chrono::Timelike;
    let now = chrono::Local::now();
    let minutes = (now.hour() * 60 + now.minute()) as u16;
    schedule.light_at(TimeOfDay(minutes))
}

#[cfg(test)]
mod tests;
