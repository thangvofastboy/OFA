//! The user's approval of a task waiting over a limit. Approval lifts the
//! running, depth and kind limits for that one task, but never the root's
//! `max_total`: the check and the move run in one transaction, so a
//! concurrent spawn cannot take the slot in between. It lifts the allowed
//! Claude profiles too, and may set the profile the task asks for.
use super::{
    Error, Placed, ProfileChange, Reason, Result, Store, TaskState, controls::paused, place::total,
    profiles::check_profile, read_limits, read_one,
};
use chrono::{DateTime, Utc};
use rusqlite::{TransactionBehavior, params};

impl Store {
    /// Moves task `id` on from `AwaitingApproval`: `Starting`, or `Queued`
    /// behind an `after` task that has not reported, or `Queued` with
    /// reason `paused` in a paused tree (it then waits for a running slot
    /// after the resume), or `Cancelled` with `dependency_failed` after one
    /// that failed. With the root's total
    /// used up it stays waiting, its reason now `max_total`. `None` when
    /// it was not waiting. `profile` changes the profile it asks for, in the
    /// same write, whatever the outcome.
    pub(crate) fn approve_waiting(
        &mut self,
        id: i64,
        profile: &ProfileChange,
        now: DateTime<Utc>,
    ) -> Result<Option<Placed>> {
        let (keep, asked) = match profile {
            ProfileChange::Keep => (true, None),
            ProfileChange::Set(asked) => (false, asked.as_deref()),
        };
        asked.map_or(Ok(()), check_profile)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let Some(task) = read_one(&transaction, id)? else {
            return Ok(None);
        };
        if task.state != TaskState::AwaitingApproval {
            return Ok(None);
        }
        if let Some(parent) = task.parent_id {
            let state = read_one(&transaction, parent)?
                .ok_or(Error::NotFound { id: parent })?
                .state;
            if !state.is_active() {
                return Err(Error::ParentNotActive { id: parent, state }.into());
            }
        }
        let dependency = match task.after_id {
            Some(after) => Some(
                read_one(&transaction, after)?
                    .ok_or(Error::NotFound { id: after })?
                    .state,
            ),
            None => None,
        };
        let root = task.root_id;
        let limits = read_limits(&transaction, root)?.ok_or(Error::NotFound { id: root })?;
        let (state, reason) =
            if dependency.is_some_and(|state| state.is_terminal() && state != TaskState::Done) {
                (TaskState::Cancelled, Some(Reason::DependencyFailed))
            } else if total(&transaction, root)? >= i64::from(limits.max_total) {
                (TaskState::AwaitingApproval, Some(Reason::MaxTotal))
            } else if dependency.is_some_and(|state| !state.is_terminal()) {
                (TaskState::Queued, None)
            } else if paused(&transaction, root)? {
                (TaskState::Queued, Some(Reason::Paused))
            } else {
                (TaskState::Starting, None)
            };
        let at = now.timestamp_millis();
        transaction.execute(
            "UPDATE tasks SET state = ?2, reason = ?3, \
             started_at = CASE WHEN ?4 THEN COALESCE(started_at, ?5) ELSE started_at END, \
             updated_at = ?5, profile = CASE WHEN ?6 THEN profile ELSE ?7 END WHERE id = ?1",
            params![
                id,
                state.as_str(),
                reason.map(Reason::as_str),
                state.is_active(),
                at,
                keep,
                asked
            ],
        )?;
        transaction.commit()?;
        Ok(Some(Placed { id, state, reason }))
    }
}
