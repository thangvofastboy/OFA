//! The agent dispatch hub's task engine: a supervisor agent the user starts
//! for a goal, the sub-agents it spawns within the limits the user
//! confirmed, their reports, and the user's approvals of requests over a
//! limit (docs/plans/2026-12-21-agent-dispatch-hub.md).
//!
//! Task trees live only in OFA's ledger (`ledger::tasks`); task agents never
//! go through `orchestrator::perform` and write nothing to agent-launcher's
//! shared database. Each agent gets its own worktree and branch through
//! [`crate::orchestrator::launch`].
//!
//! Every entry point blocks on the ledger, Git and `herdr`: run it on a
//! worker thread, never on the UI thread.

mod approve;
mod cancel;
mod controls;
mod error;
mod launch;
mod message;
mod model;
mod profiles;
mod prompt;
mod report;
mod retry;
mod spawn;
mod start;
mod switch;
pub(crate) mod tidy;
mod usage;
mod wake;
mod watch;
mod worker;

#[cfg(all(test, unix))]
#[allow(clippy::unwrap_used)]
mod tests;

pub(crate) use approve::{approve, deny};
pub(crate) use cancel::{Cancelled, cancel};
#[cfg_attr(
    not(test),
    allow(unused_imports, reason = "the Tasks tab and the phone call them")
)]
pub(crate) use controls::{edit_limits, pause, resume};
pub(crate) use error::{Error, Result};
#[cfg_attr(
    not(test),
    allow(unused_imports, reason = "the Tasks tab and the phone call it")
)]
pub(crate) use message::message;
pub(crate) use model::{Agent, LIMIT_MAX_STEP, LIMIT_MAX_TOTAL, default_limits, resolve};
#[cfg_attr(
    not(test),
    allow(
        unused_imports,
        reason = "the start dialog and the phone pick profiles"
    )
)]
pub(crate) use profiles::ProfilePick;
pub(crate) use report::{ReportRequest, Reported, report};
#[cfg_attr(
    not(test),
    allow(unused_imports, reason = "the Tasks tab and the phone call it")
)]
pub(crate) use retry::retry;
pub(crate) use spawn::{SpawnRequest, Spawned, spawn};
pub(crate) use start::{StartRequest, Started, start};
#[cfg_attr(
    not(test),
    allow(unused_imports, reason = "the Tasks tab and the phone call it")
)]
pub(crate) use switch::{Switched, switch_profile};
#[cfg_attr(not(test), allow(unused_imports, reason = "the Tasks tab reads it"))]
pub(crate) use usage::{TreeUsage, tree_usage, usage};
pub(crate) use worker::install;

use crate::ledger::{NewEntry, Store, Subject, Task, TimelineKind};
use crate::teleport::Host;
use herdr_client::ConnectTarget;
use std::{path::Path, sync::atomic::AtomicBool};

/// What every entry point works with, gathered by its caller so the engine
/// reads no process-wide state of its own.
pub(crate) struct Env<'a> {
    pub(crate) cancelled: &'a AtomicBool,
    /// `[tasks]`: the role table and default limits.
    pub(crate) config: &'a crate::config::Tasks,
    /// Reaches the host a target names; `None` when it cannot be scripted.
    pub(crate) connect: &'a dyn Fn(&ConnectTarget) -> Option<Host>,
    /// Installs the push guard in a new task worktree on this machine:
    /// `crate::guard::install_for_dispatch`.
    pub(crate) guard: &'a dyn Fn(&crate::guard::RunRef, &Path),
    /// The home directory claude-swap profiles are read from, and only
    /// that; `None` starts Claude agents without a profile.
    pub(crate) home: Option<&'a Path>,
    /// OFA's ledger file.
    pub(crate) ledger: &'a Path,
    /// The home directory `~` stands for in the company's repository rules,
    /// as `crate::config::home()` gives it; `None` matches only rules
    /// written without `~`.
    pub(crate) policy_home: Option<&'a Path>,
}

/// The pane an `ofa task` command came from, as `HERDR_PANE_ID` and the
/// connection name it: its SSH destination (`None` for this machine) and
/// Herdr session. Either spelling of a default session matches: `None` or
/// `"default"` (see [`recorded_session`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Caller {
    pub(crate) host: Option<String>,
    pub(crate) pane: String,
    pub(crate) session: Option<String>,
}

impl Caller {
    /// The open task whose agent runs in this pane.
    fn task(&self, store: &Store) -> Result<Task> {
        let host = self.host.as_deref();
        store
            .task_by_pane(
                host,
                recorded_session(host, self.session.as_deref()),
                &self.pane,
            )?
            .ok_or_else(|| Error::NotTaskPane {
                pane: self.pane.clone(),
            })
    }
}

/// The Herdr session of `host` (an SSH destination, `None` for this
/// machine) as tasks store it. On an SSH host the session is stored as
/// given, `"default"` included, and a missing one is stored as
/// `Some("default")`, since `ConnectTarget::Ssh` always names one. On this
/// machine `"default"` is stored as `None`; any other name as given.
fn recorded_session<'a>(host: Option<&str>, session: Option<&'a str>) -> Option<&'a str> {
    match (host, session) {
        (Some(_), None) => Some("default"),
        (None, Some("default")) => None,
        (_, session) => session,
    }
}

impl Env<'_> {
    fn store(&self) -> Result<Store> {
        Ok(Store::open(self.ledger)?)
    }

    fn host(&self, target: &ConnectTarget) -> Result<Host> {
        (self.connect)(target).ok_or(Error::UnsupportedHost)
    }
}

/// The timeline key of task `id`.
fn run_key(id: i64) -> String {
    format!("task-{id}")
}

/// The ledger's id of repository `repo` on `host` (an SSH destination,
/// `None` for this machine), which task runs are keyed under.
fn repository_id(host: Option<&str>, repo: &str) -> Option<uuid::Uuid> {
    let host = match host {
        Some(destination) => crate::usage::Host::Ssh(destination.to_owned()),
        None => crate::usage::Host::Local,
    };
    crate::ledger::repository_id(&host, repo)
}

/// Records `kind` in `task`'s timeline, keyed `task-<id>` under its
/// repository on `host` (an SSH destination, `None` for this machine),
/// where the task's agent runs or will. A timeline that cannot be written
/// never fails the task.
fn note(
    store: &mut Store,
    task: &Task,
    host: Option<&str>,
    kind: TimelineKind,
    actor: &str,
    payload: serde_json::Value,
) {
    let Some(repo) = repository_id(host, &task.repo) else {
        return;
    };
    let subject = Subject::Run {
        repo,
        run: run_key(task.id),
    };
    if let Err(error) = store.append(&subject, &NewEntry::now(kind, actor, payload), None) {
        tracing::warn!(%error, task = task.id, "Could not record the task in the timeline");
    }
}
