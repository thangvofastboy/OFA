//! The user's controls over a tree and its tasks: pausing a root, editing
//! its limits, finding a task's re-run, and forgetting a removed worktree.
//! A pause stops nothing that runs; placement, [`Store::promote_queued`]
//! and [`Store::approve_waiting`] read it in their own transactions, so no
//! agent starts in a paused tree.
use super::{
    Limits, MAX_TEXT_BYTES, Reason, Result, Store, TERMINAL_SQL, TaskState, bounded, bounded_names,
    names_json,
    place::{running, total},
    profiles::check_profiles,
    read_limits, read_one,
};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

impl Store {
    /// Pauses or resumes root `root`, bumping its `updated_at`. Resuming
    /// clears the `paused` reason of the tree's queued tasks, which then
    /// wait for a running slot as any queued task does. False when `root`
    /// is not an open root.
    pub(crate) fn set_paused(
        &mut self,
        root: i64,
        paused: bool,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !open_root(&transaction, root)? {
            return Ok(false);
        }
        let changed = transaction.execute(
            "UPDATE task_limits SET paused = ?2 WHERE root_id = ?1",
            params![root, paused],
        )?;
        if changed == 0 {
            return Ok(false);
        }
        if !paused {
            transaction.execute(
                "UPDATE tasks SET reason = NULL WHERE root_id = ?1 AND state = ?2 AND reason = ?3",
                params![root, TaskState::Queued.as_str(), Reason::Paused.as_str()],
            )?;
        }
        touch(&transaction, root, now)?;
        transaction.commit()?;
        Ok(true)
    }

    /// Whether root `root` is paused; false for no such root.
    pub(crate) fn is_paused(&self, root: i64) -> Result<bool> {
        paused(&self.connection, root)
    }

    /// Replaces root `root`'s limits with `new` when they still equal
    /// `was`, the limits the user edited, so a concurrent edit is never
    /// overwritten unseen. False when they changed meanwhile, `root` is not
    /// an open root, or a `max_*` of `new` is zero. The company the root was
    /// authorized under is kept.
    pub(crate) fn set_limits(
        &mut self,
        root: i64,
        was: &Limits,
        new: &Limits,
        now: DateTime<Utc>,
    ) -> Result<bool> {
        // A zero limit would leave a root that can never start a sub-agent.
        if [new.max_running, new.max_total, new.max_depth].contains(&0) {
            return Ok(false);
        }
        bounded_names(
            new.allowed_kinds
                .iter()
                .map(|kind| ("allowed_kinds", Some(kind.as_str()))),
        )?;
        let kinds = names_json("allowed_kinds", &new.allowed_kinds)?;
        bounded("allowed_kinds", &kinds, MAX_TEXT_BYTES)?;
        let profiles = check_profiles(&new.allowed_profiles)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if !open_root(&transaction, root)? || read_limits(&transaction, root)?.as_ref() != Some(was)
        {
            return Ok(false);
        }
        transaction.execute(
            "UPDATE task_limits SET max_running = ?2, max_total = ?3, max_depth = ?4, \
             allowed_kinds = ?5, budget_micro_usd = ?6, allowed_profiles = ?7 WHERE root_id = ?1",
            params![
                root,
                new.max_running,
                new.max_total,
                new.max_depth,
                kinds,
                new.budget_micro_usd,
                profiles
            ],
        )?;
        touch(&transaction, root, now)?;
        transaction.commit()?;
        Ok(true)
    }

    /// Forgets finished task `id`'s worktree and workspace once the
    /// worktree is removed, so nothing offers it again. Its `updated_at`,
    /// the time it ended, is kept. False when the task is open, missing, or
    /// has no worktree. The one write to a finished task's launch columns;
    /// [`Self::set_launch`] refuses them.
    pub(crate) fn forget_worktree(&mut self, id: i64) -> Result<bool> {
        let changed = self.connection.execute(
            &format!(
                "UPDATE tasks SET worktree = NULL, workspace = NULL \
                 WHERE id = ?1 AND worktree IS NOT NULL AND state IN ({TERMINAL_SQL})"
            ),
            params![id],
        )?;
        Ok(changed > 0)
    }

    /// The newest task that re-runs task `id`, as `retried` finds it.
    pub(crate) fn retried(&self, id: i64) -> Result<Option<i64>> {
        retried(&self.connection, id)
    }

    /// Root `root`'s children holding a running slot, and those counted
    /// against its `max_total`, as placement counts them.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn tree_counts(&self, root: i64) -> Result<(u32, u32)> {
        let count = |found: i64| u32::try_from(found).unwrap_or(u32::MAX);
        Ok((
            count(running(&self.connection, root)?),
            count(total(&self.connection, root)?),
        ))
    }
}

impl Limits {
    /// Whether `self` allows more than `old`: a larger `max_*`, a new
    /// kind, a wider profile list, or a larger budget or none where there
    /// was one.
    pub(crate) fn raises(&self, old: &Limits) -> bool {
        self.max_running > old.max_running
            || self.max_total > old.max_total
            || self.max_depth > old.max_depth
            || self.adds_kind(old)
            || self.widens_profiles(old)
            || match (old.budget_micro_usd, self.budget_micro_usd) {
                (Some(_), None) => true,
                (Some(old), Some(new)) => new > old,
                (None, _) => false,
            }
    }

    /// Whether `self` allows a kind `old` does not, compared as placement
    /// compares kinds.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(crate) fn adds_kind(&self, old: &Limits) -> bool {
        self.allowed_kinds.iter().any(|kind| {
            !old.allowed_kinds
                .iter()
                .any(|known| known.eq_ignore_ascii_case(kind))
        })
    }

    /// Whether `self` allows a Claude profile `old` does not. An empty list
    /// allows any, so emptying a list widens it and listing names where
    /// there were none narrows it.
    fn widens_profiles(&self, old: &Limits) -> bool {
        !old.allowed_profiles.is_empty()
            && (self.allowed_profiles.is_empty()
                || self
                    .allowed_profiles
                    .iter()
                    .any(|name| !old.allowed_profiles.contains(name)))
    }
}

/// Whether root `root` is paused; false for no such root.
pub(super) fn paused(connection: &Connection, root: i64) -> Result<bool> {
    Ok(connection
        .query_row(
            "SELECT paused FROM task_limits WHERE root_id = ?1",
            params![root],
            |row| row.get(0),
        )
        .optional()?
        .unwrap_or(false))
}

/// The newest task that re-runs task `id`; a re-run is always in the
/// same tree. A denied re-run never ran, so it does not count and the task
/// may be re-run again.
pub(super) fn retried(connection: &Connection, id: i64) -> Result<Option<i64>> {
    Ok(connection
        .query_row(
            "SELECT id FROM tasks WHERE root_id = (SELECT root_id FROM tasks WHERE id = ?1) \
             AND retry_of = ?1 AND state != ?2 ORDER BY id DESC LIMIT 1",
            params![id, TaskState::Denied.as_str()],
            |row| row.get(0),
        )
        .optional()?)
}

/// Whether `id` is a root that has not ended.
#[cfg_attr(not(test), allow(dead_code))]
fn open_root(connection: &Connection, id: i64) -> Result<bool> {
    Ok(read_one(connection, id)?
        .is_some_and(|task| task.parent_id.is_none() && !task.state.is_terminal()))
}

#[cfg_attr(not(test), allow(dead_code))]
fn touch(connection: &Connection, id: i64, now: DateTime<Utc>) -> Result<()> {
    connection.execute(
        "UPDATE tasks SET updated_at = ?2 WHERE id = ?1",
        params![id, now.timestamp_millis()],
    )?;
    Ok(())
}
