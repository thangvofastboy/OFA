//! The user re-running a sub-task that failed, was cancelled or ended
//! without a report, from the desktop or the phone's confirm sheet
//! (AGENTS.md exception 2026-12-22). The re-run is a new task under the same
//! parent with the same prompt and agent, waiting on its `after` task or that
//! task's re-run, placed against the tree's limits and pause like any spawn.
use super::profiles::{self, ProfilePick};
use super::{Env, Error, Result, Spawned, launch};
use crate::ledger::{
    self, NewTask, ProfileChange, Store, TaskError, TaskState, TimelineKind, actor, excerpt,
};
use chrono::Utc;

/// Re-runs task `id` under the Claude profile it asked for, or `profile`
/// when given; a name outside the tree's list waits for approval. Refused,
/// changing nothing, with:
/// - `NotFound`;
/// - `NotRetriable` unless it failed, was cancelled or ended unreported;
/// - `RootRetry` for a root, which starts again from the start dialog so
///   the company's rules are checked again;
/// - `AlreadyRetried` once it has a re-run that was not denied (a re-run
///   may itself be re-run), checked again as the re-run is inserted;
/// - `DependencyNotDone` when its `after` task ended without succeeding and
///   so did the last of that task's re-runs, which the refusal names;
/// - `ParentEnded` when its parent no longer runs.
///
/// The re-run waits on the task `waits_on` finds. Within the limits its
/// agent starts now, from that task's branch when there is one; over one
/// it waits for approval; in a paused tree, or behind an open task, it is
/// queued. Blocks.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "the Tasks tab and the phone call it")
)]
pub(crate) fn retry(env: &Env<'_>, id: i64, profile: Option<ProfilePick>) -> Result<Spawned> {
    let mut store = env.store()?;
    let task = store.task(id)?.ok_or(Error::NotFound { id })?;
    if !matches!(
        task.state,
        TaskState::Failed | TaskState::Cancelled | TaskState::FinishedUnreported
    ) {
        return Err(Error::NotRetriable {
            id,
            state: task.state,
        });
    }
    let Some(parent_id) = task.parent_id else {
        return Err(Error::RootRetry { id });
    };
    if let Some(by) = store.retried(id)? {
        return Err(Error::AlreadyRetried { id, by });
    }
    let after = match task.after_id {
        Some(after) => Some(waits_on(&store, id, after)?),
        None => None,
    };
    let parent = store
        .task(parent_id)?
        .ok_or(Error::NotFound { id: parent_id })?;
    // The ledger refuses an ended parent too; this check names it for the
    // user, and the ledger's refusal still covers a parent ending meanwhile.
    if !matches!(parent.state, TaskState::Starting | TaskState::Running) {
        return Err(Error::ParentEnded { id });
    }
    let applies = profiles::applies(&task.kind, parent.host.as_deref());
    let allowed = store
        .limits(task.root_id)?
        .map(|limits| limits.allowed_profiles)
        .unwrap_or_default();
    let profile = match profiles::choose(env, applies, &allowed, profile)? {
        ProfileChange::Keep => task.profile.clone(),
        ProfileChange::Set(profile) => profile,
    };
    let new = NewTask {
        repo: task.repo.clone(),
        title: task.title.clone(),
        prompt: task.prompt.clone(),
        role: task.role.clone(),
        kind: task.kind.clone(),
        model: task.model.clone(),
        effort: task.effort.clone(),
        profile,
        retry_of: Some(id),
    };
    let placed = store
        .insert_child(parent_id, &new, after, Utc::now())
        .map_err(|failure| match failure {
            // Each ledger refusal here means a tap or a parent's end raced
            // the checks above; answer as they would have.
            ledger::Error::Tasks(TaskError::AlreadyRetried { by, .. }) => {
                Error::AlreadyRetried { id, by }
            }
            ledger::Error::Tasks(TaskError::ParentNotActive { .. }) => Error::ParentEnded { id },
            failure => failure.into(),
        })?;
    let child = store
        .task(placed.id)?
        .ok_or(Error::NotFound { id: placed.id })?;
    super::note(
        &mut store,
        &child,
        parent.host.as_deref(),
        TimelineKind::TaskSpawned,
        actor::USER,
        serde_json::json!({
            "after": child.after_id,
            "kind": child.kind,
            "model": child.model,
            "parent": parent_id,
            "profile": child.profile,
            "prompt": excerpt(&child.prompt),
            "reason": placed.reason,
            "retry_of": id,
            "role": child.role,
            "state": placed.state,
        }),
    );
    let mut spawned = Spawned {
        after: child.after_id,
        branch: None,
        id: placed.id,
        pane: None,
        profile: child.profile.clone(),
        reason: placed.reason,
        state: placed.state,
        warning: None,
    };
    if placed.state == TaskState::Starting {
        let launched = launch::child(env, &mut store, placed.id)?;
        spawned.started(store.task(placed.id)?, launched);
    }
    Ok(spawned)
}

/// The task a re-run of task `id` waits on in place of its `after` task:
/// `after` itself unless it ended without succeeding, else its newest
/// re-run, followed until one is open or done. Placed behind a task that
/// failed, the re-run would be cancelled at once, so the chain's failed
/// end refuses with `DependencyNotDone` naming it. A denied `after` re-run
/// never ran and stands for the task it re-ran.
fn waits_on(store: &Store, id: i64, after: i64) -> Result<i64> {
    let mut current = match store.task(after)? {
        Some(task) if task.state == TaskState::Denied => task.retry_of.unwrap_or(after),
        _ => after,
    };
    // A re-run is inserted after its task, so each step moves to a larger
    // id and the walk ends.
    loop {
        let failed = store
            .task(current)?
            .is_some_and(|task| task.state.is_terminal() && task.state != TaskState::Done);
        if !failed {
            return Ok(current);
        }
        match store.retried(current)? {
            Some(next) => current = next,
            None => return Err(Error::DependencyNotDone { id, after: current }),
        }
    }
}
