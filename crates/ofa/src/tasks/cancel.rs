//! The user cancelling a task, from the desktop's dialog or the phone's
//! confirm sheet. Only the user cancels a task this way; an agent ends its
//! own sub-tasks through its report.
use super::{Env, Error, Result, report::stop};
use crate::ledger::{TaskState, TimelineKind, actor};
use chrono::Utc;
use serde::Serialize;

/// What the cancel did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Cancelled {
    /// Open sub-tasks, at any depth, cancelled with it.
    pub(crate) cancelled: Vec<i64>,
    pub(crate) id: i64,
    pub(crate) state: TaskState,
}

/// Cancels open task `id` and its open sub-tasks at any depth in one ledger
/// transaction, then stops their agents the way the watcher does: only a
/// pane still running the task's own agent gets the keys, each `herdr` call
/// bounded by `report::STALL`. A task never launched just ends; a
/// launch still in flight loses its race to the cancel, removes its
/// worktree and releases its claude-swap profile (`launch::keeps_worktree`).
/// A launched agent's worktree is kept, as the watcher keeps it: it may hold
/// uncommitted work. The sub-tasks' notices are left for the watcher to
/// deliver. Refused with `NotFound` or `NotOpen`, changing nothing. Blocks.
pub(crate) fn cancel(env: &Env<'_>, id: i64) -> Result<Cancelled> {
    let mut store = env.store()?;
    let open = [
        TaskState::Queued,
        TaskState::AwaitingApproval,
        TaskState::Starting,
        TaskState::Running,
    ];
    let Some(cancelled) =
        store.end_with_subtree(id, &open, TaskState::Cancelled, None, Utc::now())?
    else {
        return Err(match store.task(id)? {
            Some(_) => Error::NotOpen { id },
            None => Error::NotFound { id },
        });
    };
    // Read after the change, so a pane a launch recorded just before it is
    // seen; a launch cannot record one after it (`Store::set_launch`).
    let task = store.task(id)?.ok_or(Error::NotFound { id })?;
    let host = task.host.clone().or_else(|| {
        let parent = task.parent_id?;
        store
            .task(parent)
            .inspect_err(|error| {
                tracing::warn!(%error, parent, "Cannot read a cancelled task's parent for its host");
            })
            .ok()
            .flatten()?
            .host
    });
    let ids: Vec<i64> = cancelled.iter().map(|child| child.id).collect();
    super::note(
        &mut store,
        &task,
        host.as_deref(),
        TimelineKind::TaskEnded,
        actor::USER,
        serde_json::json!({
            "cancelled": ids,
            "reason": task.reason,
            "state": TaskState::Cancelled,
        }),
    );
    for stopped in std::iter::once(&task).chain(&cancelled) {
        if let Some(pane) = &stopped.pane {
            stop(env, stopped, pane);
        }
    }
    Ok(Cancelled {
        cancelled: ids,
        id,
        state: TaskState::Cancelled,
    })
}
