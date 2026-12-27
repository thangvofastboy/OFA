//! `[cleanup]`: which running Docker containers the cleanup drawer may offer
//! to stop, and whether a clean up runs on its own. Offering only ever stops
//! a container; it never removes one.
//!
//! Like other sections, a value that cannot be right refuses the file: a
//! threshold of 0, a keep name Docker could not have given a container or
//! compose project, or an automatic setting out of its bounds.
//!
//! The `auto_*` and `junk_*` flags only ask: an automatic clean up of files
//! or of junk processes also needs the user's confirm in Settings, kept
//! outside this file, so a hand edit or `ofa config set` never turns one on
//! alone.
use serde::{Deserialize, Deserializer, de::Error as _};
use std::ops::RangeInclusive;

/// Seconds an automatic clean up waits before it deletes.
pub(crate) const AUTO_DELAY_SECS: RangeInclusive<u64> = 10..=600;
/// Hours between scheduled clean ups, when on: six hours to 90 days.
pub(crate) const AUTO_EVERY_HOURS: RangeInclusive<u64> = 6..=2160;
/// GiB one automatic clean up may delete.
pub(crate) const AUTO_MAX_GIB: RangeInclusive<u64> = 1..=4096;
/// Minutes between junk process clean ups, when on: 15 minutes to 7 days.
pub(crate) const JUNK_EVERY_MINUTES: RangeInclusive<u64> = 15..=10080;
/// Seconds a junk process gets after SIGTERM before SIGKILL.
pub(crate) const JUNK_TERM_SECS: RangeInclusive<u64> = 2..=60;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Cleanup {
    /// Delete what the AI picks as safe after a scan the user started,
    /// after a short countdown.
    pub(crate) auto_after_scan: bool,
    /// The countdown of a scheduled clean up, in seconds; 60 when unset.
    #[serde(deserialize_with = "auto_delay_secs")]
    pub(crate) auto_delay_secs: u64,
    /// Hours between scheduled clean ups; 0, the default, is off.
    #[serde(deserialize_with = "auto_every_hours")]
    pub(crate) auto_every_hours: u64,
    /// The most one automatic clean up deletes, in GiB; 50 when unset.
    #[serde(deserialize_with = "auto_max_gib")]
    pub(crate) auto_max_gib: u64,
    /// Automatic clean ups also on connected SSH devices; read only while
    /// one is on.
    pub(crate) auto_ssh: bool,
    /// Awake hours a container must stay quiet (CPU and network) before it
    /// is offered as idle; 24 when unset.
    #[serde(deserialize_with = "at_least_one")]
    pub(crate) docker_idle_hours: u64,
    /// Container or compose project names never offered to stop.
    #[serde(deserialize_with = "names")]
    pub(crate) docker_keep: Vec<String>,
    /// Days a container must have been up before it is offered as long
    /// running; 14 when unset.
    #[serde(deserialize_with = "at_least_one")]
    pub(crate) docker_max_uptime_days: u64,
    /// Junk process clean ups also stop Docker containers no open project
    /// uses; read only while the junk schedule is on.
    pub(crate) junk_docker: bool,
    /// Minutes between junk process clean ups; 0, the default, is off.
    #[serde(deserialize_with = "junk_every_minutes")]
    pub(crate) junk_every_minutes: u64,
    /// Seconds a junk process gets after SIGTERM; 10 when unset.
    #[serde(deserialize_with = "junk_term_secs")]
    pub(crate) junk_term_secs: u64,
}

impl Default for Cleanup {
    fn default() -> Self {
        Self {
            auto_after_scan: false,
            auto_delay_secs: 60,
            auto_every_hours: 0,
            auto_max_gib: 50,
            auto_ssh: false,
            docker_idle_hours: 24,
            docker_keep: Vec::new(),
            docker_max_uptime_days: 14,
            junk_docker: false,
            junk_every_minutes: 0,
            junk_term_secs: 10,
        }
    }
}

impl Cleanup {
    /// Which automatic clean ups this asks for: `auto_ssh` counts only
    /// while one of the others is on.
    pub(crate) fn auto_scopes(&self) -> AutoScopes {
        let after_scan = self.auto_after_scan;
        let schedule = self.auto_every_hours > 0;
        AutoScopes {
            after_scan,
            schedule,
            ssh: self.auto_ssh && (after_scan || schedule),
        }
    }

    /// Which junk process clean ups this asks for: `junk_docker` counts
    /// only while the junk schedule is on.
    pub(crate) fn junk_scopes(&self) -> JunkScopes {
        let schedule = self.junk_every_minutes > 0;
        JunkScopes {
            docker: self.junk_docker && schedule,
            schedule,
        }
    }
}

/// An edit of a key that can turn an automatic clean up on or off, as
/// Settings and a phone make it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AutoChange {
    // keep-sorted start
    AfterScan(bool),
    /// Hours between scheduled clean ups; 0 is off.
    EveryHours(u64),
    Ssh(bool),
    // keep-sorted end
}

impl AutoChange {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::AfterScan(_) => "cleanup.auto_after_scan",
            Self::EveryHours(_) => "cleanup.auto_every_hours",
            Self::Ssh(_) => "cleanup.auto_ssh",
        }
    }

    /// The value written; `None` removes the key, so turning one off leaves
    /// a file an OFA without these keys still loads.
    pub(crate) fn value(self) -> Option<toml_edit::Value> {
        match self {
            Self::AfterScan(on) | Self::Ssh(on) => on.then(|| true.into()),
            Self::EveryHours(0) => None,
            // Out of range is refused when the edited file is checked.
            Self::EveryHours(hours) => Some(i64::try_from(hours).unwrap_or(i64::MAX).into()),
        }
    }

    pub(crate) fn apply(self, cleanup: &mut Cleanup) {
        match self {
            Self::AfterScan(on) => cleanup.auto_after_scan = on,
            Self::EveryHours(hours) => cleanup.auto_every_hours = hours,
            Self::Ssh(on) => cleanup.auto_ssh = on,
        }
    }
}

/// The automatic clean ups a `[cleanup]` asks for, each confirmed apart.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct AutoScopes {
    pub(crate) after_scan: bool,
    pub(crate) schedule: bool,
    pub(crate) ssh: bool,
}

impl AutoScopes {
    /// The scopes on here that were off in `before`.
    pub(crate) fn newly_on(self, before: Self) -> Self {
        Self {
            after_scan: self.after_scan && !before.after_scan,
            schedule: self.schedule && !before.schedule,
            ssh: self.ssh && !before.ssh,
        }
    }

    /// Whether any scope is on.
    pub(crate) fn any(self) -> bool {
        self.after_scan || self.schedule || self.ssh
    }

    /// Whether any scope is on here and was off in `before`.
    pub(crate) fn turns_on_from(self, before: Self) -> bool {
        self.newly_on(before).any()
    }
}

/// An edit of a key that can turn junk process clean up on or off, as
/// Settings and a phone make it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Settings (J5.T10) and the phone (J5.T12) use it")
)]
pub(crate) enum JunkChange {
    // keep-sorted start
    Docker(bool),
    /// Minutes between junk process clean ups; 0 is off.
    EveryMinutes(u64),
    // keep-sorted end
}

#[cfg_attr(
    not(test),
    expect(dead_code, reason = "Settings (J5.T10) and the phone (J5.T12) use it")
)]
impl JunkChange {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Docker(_) => "cleanup.junk_docker",
            Self::EveryMinutes(_) => "cleanup.junk_every_minutes",
        }
    }

    /// The value written; `None` removes the key, so turning one off leaves
    /// a file an OFA without these keys still loads.
    pub(crate) fn value(self) -> Option<toml_edit::Value> {
        match self {
            Self::Docker(on) => on.then(|| true.into()),
            Self::EveryMinutes(0) => None,
            // Out of range is refused when the edited file is checked.
            Self::EveryMinutes(minutes) => Some(i64::try_from(minutes).unwrap_or(i64::MAX).into()),
        }
    }

    pub(crate) fn apply(self, cleanup: &mut Cleanup) {
        match self {
            Self::Docker(on) => cleanup.junk_docker = on,
            Self::EveryMinutes(minutes) => cleanup.junk_every_minutes = minutes,
        }
    }
}

/// The junk process clean ups a `[cleanup]` asks for, each confirmed
/// apart. Kept apart from [`AutoScopes`], so the file clean up's confirm
/// paths never see them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct JunkScopes {
    /// Also stop Docker containers no open project uses.
    pub(crate) docker: bool,
    pub(crate) schedule: bool,
}

impl JunkScopes {
    /// The scopes on here that were off in `before`.
    pub(crate) fn newly_on(self, before: Self) -> Self {
        Self {
            docker: self.docker && !before.docker,
            schedule: self.schedule && !before.schedule,
        }
    }

    /// Whether any scope is on.
    pub(crate) fn any(self) -> bool {
        self.docker || self.schedule
    }

    /// Whether any scope is on here and was off in `before`.
    pub(crate) fn turns_on_from(self, before: Self) -> bool {
        self.newly_on(before).any()
    }
}

fn auto_delay_secs<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    within(deserializer, "auto_delay_secs", AUTO_DELAY_SECS)
}

fn auto_every_hours<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    match u64::deserialize(deserializer)? {
        0 => Ok(0),
        hours if AUTO_EVERY_HOURS.contains(&hours) => Ok(hours),
        hours => Err(D::Error::custom(format!(
            "auto_every_hours {hours} is neither 0 (off) nor within {}..={}",
            AUTO_EVERY_HOURS.start(),
            AUTO_EVERY_HOURS.end()
        ))),
    }
}

fn auto_max_gib<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    within(deserializer, "auto_max_gib", AUTO_MAX_GIB)
}

fn junk_every_minutes<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    match u64::deserialize(deserializer)? {
        0 => Ok(0),
        minutes if JUNK_EVERY_MINUTES.contains(&minutes) => Ok(minutes),
        minutes => Err(D::Error::custom(format!(
            "junk_every_minutes {minutes} is neither 0 (off) nor within {}..={}",
            JUNK_EVERY_MINUTES.start(),
            JUNK_EVERY_MINUTES.end()
        ))),
    }
}

fn junk_term_secs<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    within(deserializer, "junk_term_secs", JUNK_TERM_SECS)
}

fn within<'de, D: Deserializer<'de>>(
    deserializer: D,
    key: &str,
    bounds: RangeInclusive<u64>,
) -> Result<u64, D::Error> {
    match u64::deserialize(deserializer)? {
        value if bounds.contains(&value) => Ok(value),
        value => Err(D::Error::custom(format!(
            "{key} {value} is not within {}..={}",
            bounds.start(),
            bounds.end()
        ))),
    }
}

fn at_least_one<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
    match u64::deserialize(deserializer)? {
        0 => Err(D::Error::custom("a [cleanup] threshold must be at least 1")),
        value => Ok(value),
    }
}

fn names<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<String>, D::Error> {
    let names = Vec::<String>::deserialize(deserializer)?;
    match names
        .iter()
        .find(|name| !crate::cleanup::valid_docker_name(name))
    {
        Some(name) => Err(D::Error::custom(format!(
            "docker_keep name {name:?} is not a Docker container or compose project name"
        ))),
        None => Ok(names),
    }
}
