//! `cleanup junk`: what junk process clean up is set to and has done, read
//! from the effective config and `housekeeping.json`, and with `--list`
//! what one look finds. Read-only: turning it on and running it stay in
//! Settings > Clean up, behind its confirm.
use super::auto::{NextRun, Running, ScopeState, bounded};
use crate::{
    config::Cleanup,
    housekeeping::{
        JobKind, Record,
        run::ActiveRun,
        schedule::junk::junk_due,
        state::{Found, Read, Skip, SkipReason},
    },
    junk::Sample,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Whether junk clean up can run on this platform: Linux only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Platform {
    // keep-sorted start
    Supported,
    Unsupported,
    // keep-sorted end
}

impl Platform {
    pub(crate) fn here() -> Self {
        if cfg!(target_os = "linux") {
            Self::Supported
        } else {
            Self::Unsupported
        }
    }
}

/// What `--list` found.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum Listing {
    // keep-sorted start
    /// The look failed; the reason is for display only.
    Failed { error: String },
    Listed {
        #[serde(flatten)]
        sample: Sample,
    },
    /// Nothing was looked at.
    Skipped { reason: SkipReason },
    // keep-sorted end
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct JunkStatus {
    pub(crate) docker: ScopeState,
    pub(crate) every_minutes: u64,
    /// Junk clean ups only, newest first.
    pub(crate) history: Vec<Record>,
    pub(crate) last_attempt: Option<DateTime<Utc>>,
    pub(crate) last_finished: Option<DateTime<Utc>>,
    pub(crate) last_skip: Option<Skip>,
    /// Present only when asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) list: Option<Listing>,
    pub(crate) next: NextRun,
    pub(crate) platform: Platform,
    /// A junk clean up in progress in this OFA.
    pub(crate) running: Option<Running>,
    pub(crate) schedule: ScopeState,
    /// Anything but `ok` reads as nothing confirmed and no history.
    pub(crate) state_file: Found,
    pub(crate) term_secs: u64,
}

impl JunkStatus {
    /// The status `read` and the effective `cleanup` give at `now`, with
    /// `running` in progress, in a loop that has run for `since_launch`.
    pub(crate) fn new(
        read: &Read,
        cleanup: &Cleanup,
        running: Option<ActiveRun>,
        now: DateTime<Utc>,
        since_launch: Duration,
    ) -> Self {
        let scopes = cleanup.junk_scopes();
        let active = read.state.junk_active(scopes);
        let unconfirmed = read.state.junk_not_confirmed(scopes);
        let scope = |on: bool, not_confirmed: bool| match (on, not_confirmed) {
            (true, _) => ScopeState::On,
            (false, true) => ScopeState::NotConfirmed,
            (false, false) => ScopeState::Off,
        };
        let stamps = &read.state.jobs.processes;
        Self {
            docker: scope(active.docker, unconfirmed.docker),
            every_minutes: cleanup.junk_every_minutes,
            history: read
                .state
                .recent_history()
                .filter(|record| record.kind == JobKind::Processes)
                .cloned()
                .map(bounded)
                .collect(),
            last_attempt: stamps.last_attempt,
            last_finished: stamps.last_finished,
            last_skip: stamps.last_skip,
            list: None,
            next: junk_due(read, scopes, cleanup.junk_every_minutes, now, since_launch).into(),
            platform: Platform::here(),
            running: running
                .filter(|run| run.kind == JobKind::Processes)
                .map(Running::of),
            schedule: scope(active.schedule, unconfirmed.schedule),
            state_file: read.found,
            term_secs: cleanup.junk_term_secs,
        }
    }
}
