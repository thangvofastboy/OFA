//! The user's answer to a request waiting over a limit, from the desktop or
//! the phone. Only the user resolves these; no agent command reaches here.
use super::profiles::{self, ProfilePick};
use super::{Env, Error, Result, Spawned, launch};
use crate::ledger::{ProfileChange, ReasonChange, TaskState, TimelineKind, actor};
use chrono::Utc;

/// Approves waiting task `id`, as `profile` says: `None` keeps the Claude
/// profile it asked for, a pick replaces it, checked but not held to the
/// tree's list. The user's approval lifts `max_depth`, the allowed kinds
/// and the allowed profiles for this one task, and `max_running` only when it goes
/// straight to `starting`: then it starts with the running slots full. The
/// outcomes:
/// - `starting`: its agent starts now.
/// - `queued`: it waits behind its `after` task, and is later promoted
///   with `max_running` applied like any queued task.
/// - `awaiting_approval`, reason `max_total`: the root's total is used up.
/// - `cancelled`, reason `dependency_failed`: its `after` task failed.
/// - `Error::Ledger`, its cause the ledger's `ParentNotActive`: its parent
///   is no longer open.
///
/// Blocks.
pub(crate) fn approve(env: &Env<'_>, id: i64, profile: Option<ProfilePick>) -> Result<Spawned> {
    let mut store = env.store()?;
    let change = match profile {
        None => ProfileChange::Keep,
        Some(pick) => {
            let waiting = store.task(id)?.ok_or(Error::NotFound { id })?;
            let host = match waiting.parent_id {
                Some(parent) => store.task(parent)?.and_then(|parent| parent.host),
                None => waiting.host.clone(),
            };
            let applies = profiles::applies(&waiting.kind, host.as_deref());
            let allowed = store
                .limits(waiting.root_id)?
                .map(|limits| limits.allowed_profiles)
                .unwrap_or_default();
            profiles::choose(env, applies, &allowed, Some(pick))?
        }
    };
    let placed = store
        .approve_waiting(id, &change, Utc::now())?
        .ok_or(Error::NotWaiting { id })?;
    let task = store.task(id)?.ok_or(Error::NotFound { id })?;
    let mut spawned = Spawned {
        after: task.after_id,
        branch: None,
        id,
        pane: None,
        profile: task.profile.clone(),
        reason: placed.reason,
        state: placed.state,
        warning: None,
    };
    if placed.state == TaskState::AwaitingApproval {
        return Ok(spawned);
    }
    let parent = match task.parent_id {
        Some(parent) => store.task(parent)?,
        None => None,
    };
    super::note(
        &mut store,
        &task,
        parent.and_then(|parent| parent.host).as_deref(),
        TimelineKind::TaskApproved,
        actor::USER,
        serde_json::json!({
            "profile": task.profile,
            "reason": placed.reason,
            "state": placed.state,
        }),
    );
    if placed.state == TaskState::Starting {
        let launched = launch::child(env, &mut store, id)?;
        spawned.started(store.task(id)?, launched);
    }
    Ok(spawned)
}

/// Denies waiting task `id`; its parent is told when the watcher next
/// wakes it. Blocks.
pub(crate) fn deny(env: &Env<'_>, id: i64) -> Result<()> {
    let mut store = env.store()?;
    let denied = store.transition(
        id,
        &[TaskState::AwaitingApproval],
        TaskState::Denied,
        ReasonChange::Keep,
        Utc::now(),
    )?;
    if !denied {
        return Err(Error::NotWaiting { id });
    }
    let task = store.task(id)?.ok_or(Error::NotFound { id })?;
    let parent = match task.parent_id {
        Some(parent) => store.task(parent)?,
        None => None,
    };
    super::note(
        &mut store,
        &task,
        parent.and_then(|parent| parent.host).as_deref(),
        TimelineKind::TaskDenied,
        actor::USER,
        serde_json::json!({ "reason": task.reason }),
    );
    Ok(())
}
