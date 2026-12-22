//! The user's controls over a root's whole tree, from the desktop or the
//! phone: pausing it, so no new agent starts while running ones go on, and
//! editing its limits. The ledger enforces both in the transactions that
//! place and start tasks.
use super::{Env, Error, Result};
use crate::ledger::{Limits, Store, Task, TimelineKind, actor};
use chrono::Utc;

/// Pauses open root `root`'s tree: a sub-task requested or approved while
/// it is paused is queued. Refused with `NotFound`, `NotRoot` or `NotOpen`.
/// Blocks on the ledger.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "the Tasks tab and the phone call it")
)]
pub(crate) fn pause(env: &Env<'_>, root: i64) -> Result<()> {
    set_paused(env, root, true)
}

/// Resumes open root `root`'s tree. Its queued tasks start as running
/// slots free, at the watcher's next pass. Refused as [`pause`] is.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "the Tasks tab and the phone call it")
)]
pub(crate) fn resume(env: &Env<'_>, root: i64) -> Result<()> {
    set_paused(env, root, false)
}

/// Replaces open root `root`'s limits `was`, as the user saw them, with
/// `new`. Refused with `ZeroLimit`, `NotFound`, `NotRoot`, `NotOpen`, or
/// `LimitsChanged` when they changed meanwhile, as when the phone saved
/// first. Raising a limit does not start tasks waiting for approval.
/// Blocks on the ledger.
#[cfg_attr(
    not(test),
    allow(dead_code, reason = "the Tasks tab and the phone call it")
)]
pub(crate) fn edit_limits(env: &Env<'_>, root: i64, was: &Limits, new: &Limits) -> Result<()> {
    // As `start` checks a new root's: a zero limit would leave a root that
    // can never start a sub-agent.
    for (limit, value) in [
        ("max_running", new.max_running),
        ("max_total", new.max_total),
        ("max_depth", new.max_depth),
    ] {
        if value == 0 {
            return Err(Error::ZeroLimit { limit });
        }
    }
    let mut store = env.store()?;
    let task = open_root(&store, root)?;
    if !store.set_limits(root, was, new, Utc::now())? {
        return Err(Error::LimitsChanged { id: root });
    }
    super::note(
        &mut store,
        &task,
        task.host.as_deref(),
        TimelineKind::TaskLimitsChanged,
        actor::USER,
        serde_json::json!({ "was": limits_json(was), "limits": limits_json(new) }),
    );
    Ok(())
}

fn set_paused(env: &Env<'_>, root: i64, paused: bool) -> Result<()> {
    let mut store = env.store()?;
    let task = open_root(&store, root)?;
    // False only when the root ended since it was read.
    if !store.set_paused(root, paused, Utc::now())? {
        return Err(Error::NotOpen { id: root });
    }
    let kind = if paused {
        TimelineKind::TaskPaused
    } else {
        TimelineKind::TaskResumed
    };
    super::note(
        &mut store,
        &task,
        task.host.as_deref(),
        kind,
        actor::USER,
        serde_json::json!({}),
    );
    Ok(())
}

/// Root `id`, refused with `NotFound`, `NotRoot`, or `NotOpen` once ended.
fn open_root(store: &Store, id: i64) -> Result<Task> {
    let task = store.task(id)?.ok_or(Error::NotFound { id })?;
    if task.parent_id.is_some() {
        return Err(Error::NotRoot { id });
    }
    if task.state.is_terminal() {
        return Err(Error::NotOpen { id });
    }
    Ok(task)
}

fn limits_json(limits: &Limits) -> serde_json::Value {
    serde_json::json!({
        "allowed_kinds": limits.allowed_kinds,
        "allowed_profiles": limits.allowed_profiles,
        "budget_micro_usd": limits.budget_micro_usd,
        "max_depth": limits.max_depth,
        "max_running": limits.max_running,
        "max_total": limits.max_total,
    })
}
