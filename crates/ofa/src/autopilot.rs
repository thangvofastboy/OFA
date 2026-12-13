//! The supervised autopilot (docs/multi-agent.md, phase 7). While a
//! company's mode is supervised, the app keeps orchestrator workers for the
//! repositories the company names, plans what to do next, and queues each
//! step as a proposal: dispatch a ready issue to a member, run a finished
//! run's gates or mark it ready for review, merge an approved run's pull
//! request, or open a due routine's dispatch. It never carries out an
//! outward action on its own: only the user's approval in the queue panel
//! does, as the user, through `policy`.
//!
//! - `auto`: carrying out `auto`-level proposals unasked.
//! - `mode`: off, supervised, or auto, kept per company in the ledger.
//! - `plan`: the pure planner and the queue's de-duplication.
//! - `proposal`: what a proposal holds.
//! - `state`: the app global, modes, the queue as last read, emergency stop.
//! - `sync`: the headless orchestrator workers and what the main window knows.
//! - `runner`: the timer that plans and records.
//! - `decide`, `execute`, `merge`: approving and carrying out.
//! - `panel`, `chip`: the queue window and the status bar chip.
//!
//! In `auto` mode `auto` carries out, as the user through `policy`, each
//! proposal whose actions the company's matrix sets to `auto`.

mod auto;
mod chip;
mod decide;
mod execute;
mod merge;
mod mode;
mod panel;
mod phone;
mod plan;
mod proposal;
mod runner;
mod state;
mod sync;
pub(crate) use sync::{window_facts, windows};

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

pub(crate) use mode::AutopilotMode;
pub(crate) use panel::open as open_panel;
pub(crate) use phone::{agents, decide_waiting, favorite_on, overview, queue, stop};
pub(crate) use proposal::Proposal;
pub(crate) use runner::install;
#[cfg(test)]
pub(crate) use state::stop_in;
pub(crate) use state::{Autopilot, emergency_stop, mode, set_mode, subject, waiting};
// Only the unix control socket names it.
#[cfg(unix)]
pub(crate) use state::Stopped;

/// Why the autopilot could not do what was asked.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("The orchestrator is busy; try again in a moment")]
    Busy,
    #[error(transparent)]
    Denied(#[from] crate::policy::Denied),
    #[error(transparent)]
    Gates(#[from] crate::orchestrator::GateRefusal),
    #[error("The default company has no autopilot; create a company first")]
    ImplicitCompany,
    #[error("{item} is no longer listed")]
    ItemGone { item: String },
    #[error("No agent is known for member {member:?}; set its agent in Settings › Companies")]
    NoAgent { member: String },
    #[error("Open the orchestrator of the run's repository to run its gates")]
    NoGateView,
    #[error("OFA keeps no ledger, so the autopilot is off")]
    NoLedger,
    #[error("GitHub reports no pull request #{number}")]
    NoPullRequest { number: u64 },
    #[error("Only GitHub pull requests are merged from here")]
    NotGithub,
    #[error("The approval queue changed; this proposal is no longer waiting")]
    NotPending,
    #[error("Repository {repo} has not synced yet")]
    NotSynced { repo: String },
    #[error("No window shows a workspace of {repo}; open one to dispatch there")]
    NoWorkspace { repo: String },
    #[error(transparent)]
    PullRequest(Box<crate::Error>),
    #[error("Pull request #{number} no longer has branch {branch} as its head")]
    PullRequestMoved { number: u64, branch: String },
    #[error(transparent)]
    Routine(#[from] crate::routines::Error),
    #[error("Sign in to GitHub to merge")]
    SignIn,
    #[error("The autopilot was stopped before this approval was carried out")]
    Stopped,
    #[error("No member {member:?} in this company")]
    UnknownMember { member: String },
    #[error("Unknown merge method {method:?}")]
    UnknownMethod { method: String },
    #[error("Proposal {id} is not one this version of OFA reads")]
    Unreadable { id: i64 },
    // keep-sorted end
}
