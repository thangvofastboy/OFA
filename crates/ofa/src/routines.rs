//! Scheduled routines (docs/multi-agent.md, phase 6): a company's
//! `[[routines]]` come due on a five-field cron schedule in local time, and
//! the app offers each one's dispatch dialog already filled in. Nothing is
//! dispatched without the user confirming that dialog.
//!
//! - `cron` parses schedules and finds their next and last minutes.
//! - `plan` decides, as pure functions, what is due.
//! - `scheduler` is the app's timer: it records each fire in the ledger's
//!   `routine_fires`, at most once per scheduled minute, and keeps the
//!   notices the main windows show.
//! - `prefill` turns a routine into what the dispatch dialog starts with,
//!   and finds the workspace and item it names.
//! - `assign` opens the same dialog for work given to a member by hand.
//! - `notice` draws the "routine is due" card and opens the dialog.
//!
//! Runs missed while the app was closed are skipped, unless a routine sets
//! `catch_up = "once"`: then it comes due once when the app opens.

mod assign;
mod cron;
mod describe;
mod notice;
mod plan;
mod prefill;
mod scheduler;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

pub(crate) use assign::assign;
pub use cron::Error as CronError;
pub(crate) use cron::Schedule;
pub(crate) use describe::next_run;
#[cfg(test)]
pub(crate) use describe::relative;
pub(crate) use notice::{open_due, run_now};
pub(crate) use prefill::{ItemQuery, Prefill, Staged, workspace_for};
pub(crate) use scheduler::{Scheduler, install};
// Only the unix control socket records a manual run here.
#[cfg(unix)]
pub(crate) use scheduler::record_manual;

/// Why a routine could not be opened.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("Company {slug:?} is not the active company; choose Use on it first")]
    InactiveCompany { slug: String },
    #[error("Routine {name:?} shows a digest; it has no dispatch dialog")]
    NotADispatch { name: String },
    #[error("No ofa window is open")]
    NoWindow,
    #[error("The window shows no workspace to dispatch from; open one first")]
    NoWorkspace,
    #[error("No company {slug:?}; `ofa company list` names them")]
    UnknownCompany { slug: String },
    #[error("Company {company:?} has no member {member:?}")]
    UnknownMember { company: String, member: String },
    #[error("Company {company:?} has no routine {name:?}; `ofa routine list` names them")]
    UnknownRoutine { company: String, name: String },
    #[error("The orchestrator needs a local or SSH host")]
    Unsupported,
    #[error("No workspace in this window shows repository {repo:?}; open one there first")]
    WorkspaceNotFound { repo: String },
    // keep-sorted end
}

pub type Result<T, E = Error> = std::result::Result<T, E>;
