//! `cleanup auto`: what automatic clean up is set to and has done, read
//! from the effective config and `housekeeping.json`. Read-only: turning it
//! on stays in Settings > Clean up, behind its confirm.
use crate::{
    config::Cleanup,
    housekeeping::{
        JobKind, Record, Trigger,
        run::{ActiveRun, Phase, RunId},
        schedule::{Due, files_due},
        state::{Found, Read, Skip},
    },
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// The names one history record carries in a reply; the rest count in
/// `more`, so a reply stays far below the message bound.
pub(crate) const REPLY_ITEMS: usize = 5;
/// The longest name a reply carries, in bytes.
pub(crate) const REPLY_ITEM_BYTES: usize = 300;

/// One automatic scope.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ScopeState {
    // keep-sorted start
    /// On in the config file, but not confirmed: it does nothing.
    NotConfirmed,
    Off,
    On,
    // keep-sorted end
}

/// When the schedule runs next.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum NextRun {
    /// Not before `at`; `grace` while the app has only just started.
    At {
        at: DateTime<Utc>,
        grace: bool,
    },
    /// Due: it runs at the next check.
    Now,
    Off,
}

/// A clean up in progress in this OFA.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Running {
    pub(crate) id: RunId,
    pub(crate) kind: JobKind,
    pub(crate) phase: Phase,
    /// None for one a person started.
    pub(crate) trigger: Option<Trigger>,
    pub(crate) window_title: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct AutoStatus {
    pub(crate) after_scan: ScopeState,
    pub(crate) delay_secs: u64,
    pub(crate) every_hours: u64,
    /// Newest first.
    pub(crate) history: Vec<Record>,
    pub(crate) last_attempt: Option<DateTime<Utc>>,
    pub(crate) last_finished: Option<DateTime<Utc>>,
    pub(crate) last_skip: Option<Skip>,
    pub(crate) max_gib: u64,
    pub(crate) next: NextRun,
    pub(crate) running: Option<Running>,
    pub(crate) schedule: ScopeState,
    pub(crate) ssh: ScopeState,
    /// Anything but `ok` reads as nothing confirmed and no history.
    pub(crate) state_file: Found,
}

impl AutoStatus {
    /// The status `read` and the effective `cleanup` give at `now`, with
    /// `running` in progress, in a loop that has run for `since_launch`.
    pub(crate) fn new(
        read: &Read,
        cleanup: &Cleanup,
        running: Option<ActiveRun>,
        now: DateTime<Utc>,
        since_launch: Duration,
    ) -> Self {
        let scopes = cleanup.auto_scopes();
        let (active, unconfirmed) = (read.state.active(scopes), read.state.not_confirmed(scopes));
        let scope = |on: bool, not_confirmed: bool| match (on, not_confirmed) {
            (true, _) => ScopeState::On,
            (false, true) => ScopeState::NotConfirmed,
            (false, false) => ScopeState::Off,
        };
        let next = files_due(read, scopes, cleanup.auto_every_hours, now, since_launch).into();
        let stamps = &read.state.jobs.files;
        Self {
            after_scan: scope(active.after_scan, unconfirmed.after_scan),
            delay_secs: cleanup.auto_delay_secs,
            every_hours: cleanup.auto_every_hours,
            history: read.state.recent_history().cloned().map(bounded).collect(),
            last_attempt: stamps.last_attempt,
            last_finished: stamps.last_finished,
            last_skip: stamps.last_skip,
            max_gib: cleanup.auto_max_gib,
            next,
            running: running.map(Running::of),
            schedule: scope(active.schedule, unconfirmed.schedule),
            ssh: scope(active.ssh, unconfirmed.ssh),
            state_file: read.found,
        }
    }
}

impl From<Due> for NextRun {
    fn from(due: Due) -> Self {
        match due {
            Due::Grace(at) => Self::At { at, grace: true },
            Due::NotYet(at) => Self::At { at, grace: false },
            Due::Now => Self::Now,
            Due::Off => Self::Off,
        }
    }
}

impl Running {
    pub(super) fn of(run: ActiveRun) -> Self {
        Self {
            id: run.id,
            kind: run.kind,
            phase: run.phase,
            trigger: run.trigger.map(bounded_trigger),
            window_title: clipped(run.window_title),
        }
    }
}

/// `record` with at most [`REPLY_ITEMS`] names, and every name it carries
/// (items, host, phone) of at most [`REPLY_ITEM_BYTES`].
pub(super) fn bounded(mut record: Record) -> Record {
    if record.items.len() > REPLY_ITEMS {
        record.more = record.more.saturating_add(record.items.len() - REPLY_ITEMS);
        record.items.truncate(REPLY_ITEMS);
    }
    record.items = record.items.into_iter().map(clipped).collect();
    record.host = record.host.map(clipped);
    record.trigger = bounded_trigger(record.trigger);
    record
}

fn bounded_trigger(trigger: Trigger) -> Trigger {
    match trigger {
        Trigger::PhoneRunNow { device_id } => Trigger::PhoneRunNow {
            device_id: clipped(device_id),
        },
        trigger @ (Trigger::AfterScan | Trigger::RunNow | Trigger::Schedule) => trigger,
    }
}

/// `text` cut to at most [`REPLY_ITEM_BYTES`], ending in "…" when cut.
fn clipped(mut text: String) -> String {
    if text.len() > REPLY_ITEM_BYTES {
        let mut end = REPLY_ITEM_BYTES - '\u{2026}'.len_utf8();
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push('\u{2026}');
    }
    text
}
