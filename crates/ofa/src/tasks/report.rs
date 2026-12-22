//! A task's agent reporting its outcome. The report is stored bounded; the
//! parent learns of it from a fixed notice (P2.T2), never from its text.
use super::{Caller, Env, Error, Result, run_key};
use crate::ledger::{Closed, MAX_TEXT_BYTES, ReportStatus, Task, TaskState, TimelineKind, excerpt};
use crate::orchestrator::target_at;
use crate::teleport::{AgentKind, Host};
use chrono::Utc;
use herdr_client::shell_quote;
use serde::Serialize;
use std::time::Duration;

/// How long a `herdr` call that stops or tells an agent may stay silent
/// before it is given up. The watcher makes these in its passes, which must
/// stay well under the gap bound that restarts its grace timers (twice the
/// longest between passes, 20 s); tests wait less.
#[cfg(not(test))]
pub(super) const STALL: Duration = Duration::from_secs(10);
#[cfg(test)]
pub(super) const STALL: Duration = Duration::from_secs(2);

/// What the agent reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReportRequest {
    /// Report `done` though the worktree has uncommitted changes.
    pub(crate) allow_dirty: bool,
    /// With `done`, cancel the task's open sub-tasks and stop their agents;
    /// `failed` always does.
    pub(crate) cancel_children: bool,
    pub(crate) status: ReportStatus,
    pub(crate) text: String,
}

/// What the report did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Reported {
    /// Open sub-tasks cancelled with the report.
    pub(crate) cancelled: Vec<i64>,
    pub(crate) id: i64,
    pub(crate) state: TaskState,
}

/// Stores `caller`'s report. `done` is refused while the task has open
/// sub-tasks, unless they are cancelled with it, and while its worktree
/// has uncommitted changes, unless allowed; `failed` always goes through
/// and cancels the open sub-tasks, so none is left under a failed task.
/// The sub-tasks are cancelled with the report in one ledger transaction;
/// their agents are stopped after it. Blocks.
pub(crate) fn report(env: &Env<'_>, caller: &Caller, request: &ReportRequest) -> Result<Reported> {
    if request.text.len() > MAX_TEXT_BYTES {
        return Err(Error::ReportTooLarge {
            size: request.text.len(),
            limit: MAX_TEXT_BYTES,
        });
    }
    let mut store = env.store()?;
    let task = caller.task(&store)?;
    if !matches!(task.state, TaskState::Starting | TaskState::Running) {
        return Err(Error::NotOpen { id: task.id });
    }
    let done = request.status == ReportStatus::Done;
    if done && !request.allow_dirty && dirty(env, &task)? {
        return Err(Error::DirtyWorktree { id: task.id });
    }
    let closed = store.close(
        task.id,
        &[TaskState::Starting, TaskState::Running],
        request.status,
        &request.text,
        request.cancel_children || !done,
        Utc::now(),
    )?;
    let cancelled = match closed {
        Closed::NotOpen => return Err(Error::NotOpen { id: task.id }),
        Closed::OpenChildren(children) => {
            return Err(Error::OpenChildren {
                id: task.id,
                children,
            });
        }
        Closed::Reported(cancelled) => cancelled,
    };
    for child in &cancelled {
        if let Some(pane) = &child.pane {
            stop(env, child, pane);
        }
    }
    let cancelled: Vec<i64> = cancelled.iter().map(|child| child.id).collect();
    super::note(
        &mut store,
        &task,
        task.host.as_deref(),
        TimelineKind::TaskReported,
        &run_key(task.id),
        serde_json::json!({
            "cancelled": cancelled,
            "report": excerpt(&request.text),
            "status": request.status,
        }),
    );
    Ok(Reported {
        cancelled,
        id: task.id,
        state: match request.status {
            ReportStatus::Done => TaskState::Done,
            ReportStatus::Failed => TaskState::Failed,
        },
    })
}

/// Whether `task`'s worktree has uncommitted changes, untracked files
/// included: they would not reach the supervisor either. The script prints
/// one byte at most, however large the change, and fails when Git does.
fn dirty(env: &Env<'_>, task: &Task) -> Result<bool> {
    let Some(worktree) = &task.worktree else {
        return Ok(false);
    };
    let host = env.host(&target_at(task.host.as_deref(), task.session.as_deref()))?;
    let output = host
        .capture(&dirty_script(worktree), env.cancelled)
        .map_err(|source| Error::Script {
            operation: "Reading the worktree's status",
            source,
        })?;
    Ok(!output.is_empty())
}

/// Prints `d` when the worktree at `worktree` has changes, else nothing;
/// fails when Git does.
pub(super) fn dirty_script(worktree: &str) -> String {
    format!(
        "changes=$(git -C {} status --porcelain) || exit 1\n[ -z \"$changes\" ] || printf d\n",
        shell_quote(worktree)
    )
}

/// Sends Escape and Ctrl+C to cancelled `task`'s agent in `pane`, as the
/// orchestrator's Stop does, only while the pane runs the task's own agent
/// (see [`runs_own_agent`]): a pane id is reused once its agent is gone, and
/// a stop must not reach another one. Each call gives up after [`STALL`]
/// of silence. A stop that fails is logged: the task is cancelled either
/// way.
pub(super) fn stop(env: &Env<'_>, task: &Task, pane: &str) {
    let host = match env.host(&target_at(task.host.as_deref(), task.session.as_deref())) {
        Ok(host) => host,
        Err(error) => {
            tracing::warn!(%error, task = task.id, "Cannot reach a cancelled task's agent");
            return;
        }
    };
    match own_agent(env, &host, task, pane) {
        Ok(true) => {}
        Ok(false) => {
            tracing::info!(
                task = task.id,
                "A cancelled task's pane no longer runs its agent"
            );
            return;
        }
        Err(error) => {
            tracing::warn!(
                %error,
                task = task.id,
                "Could not read what a cancelled task's pane runs; its agent is not stopped"
            );
            return;
        }
    }
    for key in ["esc", "ctrl+c"] {
        let line = Host::herdr_line(&["agent", "send-keys", pane, key]);
        if let Err(error) = host.capture_within(&line, STALL, env.cancelled) {
            tracing::warn!(%error, task = task.id, "Could not stop a cancelled task's agent");
            return;
        }
    }
}

/// Whether `pane` on `host` still runs `task`'s own agent (see
/// [`runs_own_agent`]), asking `herdr agent get` and giving up after
/// [`STALL`] of silence. A pane that could not be read is an error, never a
/// no.
pub(super) fn own_agent(
    env: &Env<'_>,
    host: &Host,
    task: &Task,
    pane: &str,
) -> herdr_client::Result<bool> {
    let shown = host.capture_within(
        &Host::herdr_line(&["agent", "get", pane]),
        STALL,
        env.cancelled,
    );
    runs_own_agent(task, shown)
}

/// Whether `shown`, what `herdr agent get` gave for `task`'s pane, is
/// `task`'s own agent: its kind, in the terminal recorded at its launch. A
/// recorded terminal Herdr does not name is not confirmed, so `false`; only
/// a task recorded without one is judged by its kind alone. Herdr refusing with `agent_not_found` means
/// the pane runs no agent: `false`; any other failure is returned, so a
/// pane that could not be read is not taken for an empty one.
pub(super) fn runs_own_agent(
    task: &Task,
    shown: herdr_client::Result<Vec<u8>>,
) -> herdr_client::Result<bool> {
    let output = match shown {
        Ok(output) => output,
        Err(herdr_client::Error::ScriptExit { stderr, .. }) if no_agent(&stderr) => {
            return Ok(false);
        }
        Err(error) => return Err(error),
    };
    let Ok(shown) = serde_json::from_slice::<serde_json::Value>(&output) else {
        return Ok(false);
    };
    let field = |name: &str| {
        shown
            .pointer(&format!("/result/agent/{name}"))
            .and_then(serde_json::Value::as_str)
            .filter(|value| !value.is_empty())
    };
    let kind = field("agent").and_then(AgentKind::parse);
    if kind.is_none() || kind != task.agent_kind().ok() {
        return Ok(false);
    }
    let recorded = task.terminal.as_deref().filter(|id| !id.is_empty());
    Ok(recorded.is_none_or(|recorded| field("terminal_id") == Some(recorded)))
}

/// Whether a failed `herdr agent get`'s `stderr` ends with Herdr's error
/// envelope saying the pane has no agent.
fn no_agent(stderr: &str) -> bool {
    stderr
        .lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .and_then(|line| serde_json::from_str::<serde_json::Value>(line.trim()).ok())
        .is_some_and(|envelope| {
            envelope
                .pointer("/error/code")
                .and_then(serde_json::Value::as_str)
                == Some("agent_not_found")
        })
}
