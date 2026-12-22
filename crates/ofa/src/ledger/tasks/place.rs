//! Where a new task lands against its root's limits, the counts those
//! limits are checked against, and the insert itself. Each runs inside
//! its caller's transaction.
use super::{Limits, NewTask, Reason, Result, TaskState, controls::paused, sql_list};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, params};

/// The children of `root` holding a running slot.
pub(super) fn running(connection: &Connection, root: i64) -> Result<i64> {
    let active = sql_list(
        TaskState::ALL
            .iter()
            .copied()
            .filter(|state| state.is_active()),
    );
    Ok(connection.query_row(
        &format!(
            "SELECT COUNT(*) FROM tasks WHERE root_id = ?1 AND parent_id IS NOT NULL \
             AND state IN ({active})"
        ),
        params![root],
        |row| row.get(0),
    )?)
}

/// The children of `root` counted against its `max_total`: a child uses
/// up the total once it starts, or while it is queued to; requests that
/// never ran (waiting, denied, or cancelled first, such as after a failed
/// dependency) do not.
pub(super) fn total(connection: &Connection, root: i64) -> Result<i64> {
    Ok(connection.query_row(
        "SELECT COUNT(*) FROM tasks WHERE root_id = ?1 AND parent_id IS NOT NULL \
         AND (started_at IS NOT NULL OR state = ?2)",
        params![root, TaskState::Queued.as_str()],
        |row| row.get(0),
    )?)
}

/// Where a child at `depth` of `kind`, asking for Claude `profile`, lands
/// under `root`. A failed dependency cancels it outright; then each limit in
/// turn sends it to approval; a pending dependency queues it; else it starts
/// if a running slot is free, or queues with reason `paused` in a paused
/// tree.
pub(super) fn place(
    connection: &Connection,
    root: i64,
    depth: u32,
    limits: &Limits,
    kind: &str,
    profile: Option<&str>,
    dependency: Option<TaskState>,
) -> Result<(TaskState, Option<Reason>)> {
    if dependency.is_some_and(|state| state.is_terminal() && state != TaskState::Done) {
        return Ok((TaskState::Cancelled, Some(Reason::DependencyFailed)));
    }
    let waiting = |reason| Ok((TaskState::AwaitingApproval, Some(reason)));
    if depth > limits.max_depth {
        return waiting(Reason::MaxDepth);
    }
    if !limits
        .allowed_kinds
        .iter()
        .any(|allowed| allowed.eq_ignore_ascii_case(kind))
    {
        return waiting(Reason::KindNotAllowed);
    }
    // Exact: claude-swap names are files, and names differing only in case
    // are two profiles. An empty list allows any.
    if let Some(profile) = profile
        && !limits.allowed_profiles.is_empty()
        && !limits
            .allowed_profiles
            .iter()
            .any(|allowed| allowed == profile)
    {
        return waiting(Reason::ProfileNotAllowed);
    }
    if total(connection, root)? >= i64::from(limits.max_total) {
        return waiting(Reason::MaxTotal);
    }
    if dependency.is_some_and(|state| !state.is_terminal()) {
        return Ok((TaskState::Queued, None));
    }
    if running(connection, root)? >= i64::from(limits.max_running) {
        return waiting(Reason::MaxRunning);
    }
    if paused(connection, root)? {
        return Ok((TaskState::Queued, Some(Reason::Paused)));
    }
    Ok((TaskState::Starting, None))
}

/// Inserts a task, a root when `tree` (root, parent) is `None`, and
/// returns its id.
#[expect(clippy::too_many_arguments, reason = "one row's columns")]
pub(super) fn insert(
    connection: &Connection,
    task: &NewTask,
    tree: Option<(i64, i64)>,
    depth: u32,
    after: Option<i64>,
    state: TaskState,
    reason: Option<Reason>,
    now: DateTime<Utc>,
) -> Result<i64> {
    let at = now.timestamp_millis();
    connection.execute(
        "INSERT INTO tasks (root_id, parent_id, repo, title, prompt, role, kind, model, effort, \
         state, after_id, reason, depth, created_at, started_at, updated_at, retry_of, profile) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?14, ?16, ?17)",
        params![
            tree.map_or(0, |(root, _)| root),
            tree.map(|(_, parent)| parent),
            task.repo,
            task.title,
            task.prompt,
            task.role,
            task.kind,
            task.model,
            task.effort,
            state.as_str(),
            after,
            reason.map(Reason::as_str),
            depth,
            at,
            state.is_active().then_some(at),
            task.retry_of,
            task.profile
        ],
    )?;
    let id = connection.last_insert_rowid();
    if tree.is_none() {
        connection.execute("UPDATE tasks SET root_id = id WHERE id = ?1", params![id])?;
    }
    Ok(id)
}
