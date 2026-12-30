//! OFA's own ledger: per-run timelines, review states, token costs,
//! routine fires, and each company's autopilot mode and approval queue, in
//! `<state dir>/ledger.sqlite3`.
//!
//! It is deliberately separate from the shared per-repository database the
//! orchestrator reads (`orchestrator/store.rs`, agent-launcher's contract):
//! nothing here writes there. Runs are keyed by the repository's UUID, as
//! [`crate::orchestrator::Repository::id`] derives it, and `runs.id`.
//!
//! The app records through one process-wide [`LedgerHandle`], installed at
//! startup by the normal app only, so tests and fixtures never touch the
//! user's ledger; code that records takes it from [`global`] and does
//! nothing without one.

mod autopilot;
mod cost;
mod digest;
mod error;
mod handle;
mod members;
mod migrate;
mod purge;
mod review;
mod routines;
mod store;
mod tasks;
mod timeline;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

#[cfg(test)]
pub(crate) use autopilot::MAX_PROPOSAL_BYTES;
pub(crate) use autopilot::{MAX_PENDING, NewProposal, ProposalStatus, StoredProposal};
pub(crate) use cost::{
    CostFilter, CostSample, CostTotals, Cursor, HostScope, ModelCost, RunCost, Tokens, Worktree,
};
pub(crate) use digest::read_digest;
pub use error::{Error, Result};
pub(crate) use handle::read_timeline;
pub(crate) use handle::{
    LedgerHandle, read_company_cost, read_company_member_costs, read_company_run_costs,
};
pub(crate) use members::{
    OpenRun, read_company_merged_counts, read_company_merged_runs, read_company_open_runs,
};
#[cfg(test)]
pub(crate) use migrate::SCHEMA_VERSION;
pub(crate) use review::{ReviewEvent, ReviewState, transition};
pub(crate) use routines::{FireOutcome, LastFire};
pub(crate) use store::{Store, StoredMeta};
pub(crate) use tasks::{
    Closed, Error as TaskError, Launch as TaskLaunch, Limits, MAX_TEXT_BYTES, NewTask,
    ProfileChange, Reason, ReasonChange, ReportStatus, Task, TaskState,
};
pub(crate) use timeline::{
    Entry, MAX_ROWS, MAX_RUN_CHARS, NewEntry, Query, RunMeta, Subject, TimelineKind, actor,
    excerpt, failure_top,
};

use crate::orchestrator::Repository;
use std::{
    path::{Path, PathBuf},
    sync::OnceLock,
};
use uuid::Uuid;

const FILE: &str = "ledger.sqlite3";

static GLOBAL: OnceLock<LedgerHandle> = OnceLock::new();

/// The ledger file in OFA's state directory.
pub(crate) fn path() -> Option<PathBuf> {
    crate::preferences::state_dir().map(|dir| dir.join(FILE))
}

/// Starts the app's ledger worker. Only the normal app calls it, once.
pub(crate) fn install() {
    let Some(path) = path() else {
        tracing::warn!("No state directory; the run timeline is off");
        return;
    };
    match LedgerHandle::start(path) {
        Ok(handle) => {
            let _ = GLOBAL.set(handle);
        }
        Err(error) => tracing::warn!(%error, "Cannot start the ledger"),
    }
}

/// The app's ledger, when it runs one.
pub(crate) fn global() -> Option<&'static LedgerHandle> {
    GLOBAL.get()
}

/// The repository UUID of `repo_key`, a Git common directory as the
/// daemon's snapshot names it, on `host`. `None` where the orchestrator
/// keys no repositories, such as a WSL distribution.
pub(crate) fn repository_id(host: &crate::usage::Host, repo_key: &str) -> Option<Uuid> {
    let repository = match host {
        crate::usage::Host::Local => Repository::Local(Path::new(repo_key).to_owned()),
        crate::usage::Host::Ssh(destination) => Repository::Ssh {
            destination: destination.clone(),
            git_dir: repo_key.to_owned(),
        },
        crate::usage::Host::Wsl(_) => return None,
    };
    Some(repository.id())
}

/// The host whose repositories a daemon reached through `target` holds, as
/// the orchestrator keys them; `None` where it keys none.
pub(crate) fn host_of(target: &herdr_client::ConnectTarget) -> Option<crate::usage::Host> {
    match target {
        herdr_client::ConnectTarget::Local | herdr_client::ConnectTarget::Session { .. } => {
            Some(crate::usage::Host::Local)
        }
        herdr_client::ConnectTarget::Ssh { target, .. } => {
            Some(crate::usage::Host::Ssh(target.clone()))
        }
        _ => None,
    }
}

/// Records `entry` for the run on `branch` of `repo_key` on `host`, if the
/// app runs a ledger and a dispatched run works there.
pub(crate) fn record_on_branch(
    host: &crate::usage::Host,
    repo_key: &str,
    branch: &str,
    entry: NewEntry,
) {
    let (Some(ledger), Some(repo)) = (global(), repository_id(host, repo_key)) else {
        return;
    };
    ledger.record(
        Subject::Branch {
            repo,
            branch: branch.to_owned(),
        },
        entry,
    );
}

/// One repository's runs in a ledger: what orchestrator actions record to.
#[derive(Clone, Debug)]
pub(crate) struct RepoLedger {
    handle: LedgerHandle,
    repo: Uuid,
}

impl RepoLedger {
    pub(crate) fn new(handle: LedgerHandle, repo: Uuid) -> Self {
        Self { handle, repo }
    }

    /// The repository's UUID, as its runs are keyed.
    pub(crate) fn repo(&self) -> Uuid {
        self.repo
    }

    pub(crate) fn record(&self, run: &str, entry: NewEntry) {
        self.handle.record(
            Subject::Run {
                repo: self.repo,
                run: run.to_owned(),
            },
            entry,
        );
    }

    /// A newly dispatched run: its metadata, so later entries can find it
    /// by branch, with its first entry.
    pub(crate) fn dispatched(&self, run: &str, meta: RunMeta, entry: NewEntry) {
        self.handle
            .record_with_meta(self.repo, run.to_owned(), meta, entry);
    }
}
