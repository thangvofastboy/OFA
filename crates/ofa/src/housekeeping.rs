//! Work OFA runs for the user's machine beyond what they click: clean up of
//! files and of junk processes. What both kinds share lives here, so neither
//! is shaped for the other: the run in progress across every window
//! ([`run`]), what started it, and what each run leaves in the history.
pub(crate) mod devices;
pub(crate) mod lock;
pub(crate) mod run;
pub(crate) mod schedule;
pub(crate) mod state;

pub(crate) use state::Error;

use serde::{Deserialize, Serialize};

/// The most item names a history record keeps.
pub(crate) const MAX_RECORD_ITEMS: usize = 50;

/// A kind of housekeeping job.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum JobKind {
    Files,
    Processes,
}

/// What started an automatic run. A run a person starts in the drawer has
/// none, and is never recorded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub(crate) enum Trigger {
    /// The drawer's "delete automatically after a scan".
    AfterScan,
    /// A paired phone's run now, by its `Device.id`.
    PhoneRunNow {
        device_id: String,
    },
    /// Settings' run now, which junk process clean up has and the file
    /// clean up does not.
    RunNow,
    Schedule,
}

/// Why an automatic run passed over an SSH device without deleting
/// anything; its record says so beside the outcome.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum HostSkip {
    // keep-sorted start
    /// Another clean up held the run, or the drawer of the window that
    /// reaches it showed or ran something.
    Busy,
    /// The job's run before it was cancelled, which ends the job.
    Cancelled,
    /// No window was connected to it.
    Disconnected,
    /// A running program uses everything it offered, or its `ps` could not
    /// say which programs run.
    InUse,
    /// SSH devices, or the schedule, were turned off in the config since
    /// the job began.
    TurnedOff,
    /// Its scan could not say which device it is, so a removal could not
    /// be pinned to it.
    Unidentified,
    /// Its scan failed: not reached, or a system the clean up does not
    /// support.
    Unreachable,
    // keep-sorted end
}

/// How a recorded run ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Outcome {
    Cancelled,
    Done,
}

/// What a run did, by kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum JobResult {
    Files {
        freed: u64,
        left: usize,
        removed: usize,
    },
    Processes {
        /// How many needed SIGKILL; 0 in an older record.
        #[serde(default)]
        forced: usize,
        left: usize,
        /// Resident bytes of what was stopped; 0 in an older record.
        #[serde(default)]
        memory: u64,
        stopped: usize,
    },
}

impl JobResult {
    /// A run of `kind` that did nothing.
    pub(crate) fn nothing(kind: JobKind) -> Self {
        match kind {
            JobKind::Files => Self::Files {
                freed: 0,
                left: 0,
                removed: 0,
            },
            JobKind::Processes => Self::Processes {
                forced: 0,
                left: 0,
                memory: 0,
                stopped: 0,
            },
        }
    }
}

/// One automatic run in the history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Record {
    pub(crate) at: chrono::DateTime<chrono::Utc>,
    /// The SSH device it ran on; None for this machine.
    pub(crate) host: Option<String>,
    pub(crate) id: run::RunId,
    /// What it named, at most [`MAX_RECORD_ITEMS`].
    pub(crate) items: Vec<String>,
    pub(crate) kind: JobKind,
    /// How many names `items` left out.
    pub(crate) more: usize,
    pub(crate) outcome: Outcome,
    pub(crate) result: JobResult,
    /// Why it passed over its SSH device; absent for a run that went
    /// ahead and in an older OFA's record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) skipped: Option<HostSkip>,
    pub(crate) trigger: Trigger,
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
