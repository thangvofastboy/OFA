//! The junk process clean up's schedule, beside the files job's: when it
//! is due, what keeps it from running, and its check in the loop. It
//! shares the loop, the run claim, the run lock and the history with the
//! files job, and keeps its own stamps in `jobs.processes`.
//!
//! Unlike files, battery, an open drawer and a countdown never keep it from
//! running: stopping junk saves power, and the run claim already keeps it
//! apart from a file clean up.
use super::{Begun, Check, Checked, Due, Facts, Ready, TICK, due, record_skip};
use crate::{
    config::{Cleanup, JunkScopes},
    housekeeping::{
        JobKind,
        state::{Read, SkipReason, read_at},
    },
};
use chrono::{DateTime, Utc};
use std::{path::Path, time::Duration};

/// What a check knows of the junk process clean up on this machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct JunkCheck {
    /// `[cleanup] junk_every_minutes`; 0 is off.
    pub(crate) every_minutes: u64,
    /// OFA runs as root, which junk clean up refuses.
    pub(crate) runs_as_root: bool,
    /// The effective config's junk scopes.
    pub(crate) scopes: JunkScopes,
    /// Junk clean up runs on this platform: Linux only.
    pub(crate) supported: bool,
}

impl JunkCheck {
    /// This machine's, under `cleanup`.
    pub(crate) fn of(cleanup: &Cleanup) -> Self {
        Self {
            every_minutes: cleanup.junk_every_minutes,
            runs_as_root: runs_as_root(),
            scopes: cleanup.junk_scopes(),
            supported: cfg!(target_os = "linux"),
        }
    }
}

#[cfg(unix)]
fn runs_as_root() -> bool {
    rustix::process::geteuid().is_root()
}

// Junk clean up is unsupported off Linux, which refuses first anyway.
#[cfg(not(unix))]
fn runs_as_root() -> bool {
    false
}

/// When the junk job of `read` runs next under the effective `scopes` and
/// `every_minutes`: off unless its schedule scope is on and armed.
///
/// `last_attempt` is the instant of the check that began the last run, and
/// checks come at least `CHECK_EVERY` apart on the monotonic clock, so a
/// wall clock a little behind would push a run due at every check to the
/// next one. A check up to one [`TICK`] early counts as due.
pub(crate) fn junk_due(
    read: &Read,
    scopes: JunkScopes,
    every_minutes: u64,
    now: DateTime<Utc>,
    since_launch: Duration,
) -> Due {
    let active = read.state.junk_active(scopes).schedule;
    let every = i64::try_from(every_minutes)
        .ok()
        .filter(|minutes| *minutes > 0)
        .and_then(chrono::Duration::try_minutes)
        .filter(|_| active);
    let slack = chrono::Duration::from_std(TICK).unwrap_or_default();
    match due(
        now,
        read.state.jobs.processes.last_attempt,
        every,
        since_launch,
    ) {
        Due::NotYet(at) if now + slack >= at => Due::Now,
        due => due,
    }
}

/// The first guard that keeps a junk run from starting. `confirmed` says
/// whether the junk schedule is armed: a scheduled job is off without it,
/// so only a run now meets that guard. A machine that can never run it
/// (root, another platform) says so before asking for a confirm that would
/// not help. Another OFA holding the run lock is found when the job begins.
pub(crate) fn junk_guard(facts: Facts, junk: &JunkCheck, confirmed: bool) -> Option<SkipReason> {
    if facts.busy {
        Some(SkipReason::Busy)
    } else if !facts.local_peer {
        Some(SkipReason::NoLocalPeer)
    } else if junk.runs_as_root {
        Some(SkipReason::RunsAsRoot)
    } else if !junk.supported {
        Some(SkipReason::Unsupported)
    } else if !confirmed {
        Some(SkipReason::NotConfirmed)
    } else {
        None
    }
}

impl Check {
    /// When the junk job of `read` runs next.
    fn junk_due(&self, read: &Read) -> Due {
        junk_due(
            read,
            self.junk.scopes,
            self.junk.every_minutes,
            self.now,
            self.since_launch,
        )
    }

    /// When the job of `kind` runs next.
    pub(super) fn due_of(&self, kind: JobKind, read: &Read) -> Due {
        match kind {
            JobKind::Files => self.due(read),
            JobKind::Processes => self.junk_due(read),
        }
    }
}

/// `facts` while the loop still holds the run lock of a run it started,
/// until that run's record is written: busy, so a job due meanwhile skips
/// `busy` rather than taking this process for another OFA.
pub(crate) fn holding(facts: Option<Facts>, held: bool) -> Option<Facts> {
    facts.map(|facts| Facts {
        busy: facts.busy || held,
        ..facts
    })
}

/// What beginning a due job found, as a check reports it.
pub(super) fn begun(begun: Begun) -> (Checked, Option<Ready>) {
    match begun {
        Begun::Ready(ready) => (Checked::Due, Some(ready)),
        Begun::NotDue => (Checked::Off, None),
        Begun::Skipped(reason) => (Checked::Skipped(reason), None),
    }
}

/// The loop's junk check of the state file at `path`, after the files
/// job's: whether it is due and, if so, whether a guard keeps it. A files
/// job begun in this check (`files_began`) makes it skip busy, so one job
/// begins per check. A skip is recorded in `jobs.processes` when its
/// reason is new. Blocking.
pub(crate) fn check_junk_at(
    path: &Path,
    check: &Check,
    files_began: bool,
) -> crate::Result<Checked> {
    let read = read_at(path);
    match check.junk_due(&read) {
        Due::Off => return Ok(Checked::Off),
        Due::Grace(at) | Due::NotYet(at) => return Ok(Checked::Waiting(at)),
        Due::Now => {}
    }
    let facts = Facts {
        busy: check.facts.busy || files_began,
        ..check.facts
    };
    let Some(reason) = junk_guard(facts, &check.junk, true) else {
        return Ok(Checked::Due);
    };
    record_skip(path, &read, JobKind::Processes, reason, check.now)?;
    Ok(Checked::Skipped(reason))
}
