//! What the task watcher reads and changes: the open tasks it keeps timers
//! for, the notices it owes parents, and ending a task whose agent stopped
//! together with its open sub-tasks, in one `BEGIN IMMEDIATE` transaction.
use super::{
    Reason, Result, Store, TERMINAL_SQL, Task, TaskState, open_states, read_one,
    report::cancel_open, report::open_descendants, select,
};
use chrono::{DateTime, Utc};
use rusqlite::{TransactionBehavior, params};

/// The most tasks one watcher pass reads of each kind.
pub(crate) const MAX_WATCHED: usize = 512;

impl Store {
    /// Whether any task is open or owes its parent a notice: the watcher's
    /// cheap check before it does anything else.
    pub(crate) fn tasks_to_watch(&self) -> Result<bool> {
        Ok(self.connection.query_row(
            &format!(
                "SELECT EXISTS (SELECT 1 FROM tasks WHERE state NOT IN ({TERMINAL_SQL}) \
                 OR (parent_id IS NOT NULL AND notice_delivered = 0))"
            ),
            [],
            |row| row.get(0),
        )?)
    }

    /// The open tasks, oldest first, at most [`MAX_WATCHED`].
    pub(crate) fn open_tasks(&self) -> Result<Vec<Task>> {
        select(
            &self.connection,
            &format!("state NOT IN ({TERMINAL_SQL}) ORDER BY id LIMIT ?1"),
            params![MAX_WATCHED as i64],
        )
    }

    /// Whether `parent` has an open sub-task, or a sub-task whose notice is
    /// not delivered yet: what a supervisor waits for. Asked of the ledger,
    /// not of the capped lists above, so no sub-task is missed.
    pub(crate) fn waiting_on_children(&self, parent: i64) -> Result<bool> {
        Ok(self.connection.query_row(
            &format!(
                "SELECT EXISTS (SELECT 1 FROM tasks WHERE parent_id = ?1 \
                 AND (state NOT IN ({TERMINAL_SQL}) OR notice_delivered = 0))"
            ),
            params![parent],
            |row| row.get(0),
        )?)
    }

    /// Terminal sub-tasks whose notice is not delivered yet, oldest first,
    /// at most [`MAX_WATCHED`]. A root's own notice is the user's, not a
    /// parent's, so roots are never listed.
    pub(crate) fn undelivered_notices(&self) -> Result<Vec<Task>> {
        select(
            &self.connection,
            &format!(
                "parent_id IS NOT NULL AND notice_delivered = 0 AND state IN ({TERMINAL_SQL}) \
                 ORDER BY id LIMIT ?1"
            ),
            params![MAX_WATCHED as i64],
        )
    }

    /// Moves task `id` from any of `from` to terminal `to` with `reason`,
    /// or none: a reason left from a wait no longer says why it ended. It
    /// cancels its open sub-tasks at any depth in the same transaction. `None` when it was in
    /// none of `from`; else the sub-tasks cancelled, as they were before
    /// (their panes still name their agents), oldest first.
    pub(crate) fn end_with_subtree(
        &mut self,
        id: i64,
        from: &[TaskState],
        to: TaskState,
        reason: Option<Reason>,
        now: DateTime<Utc>,
    ) -> Result<Option<Vec<Task>>> {
        let Some(from) = open_states(from, to).filter(|_| to.is_terminal()) else {
            return Ok(None);
        };
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let Some(task) = read_one(&transaction, id)? else {
            return Ok(None);
        };
        let changed = transaction.execute(
            &format!(
                "UPDATE tasks SET state = ?2, reason = ?3, updated_at = ?4 \
                 WHERE id = ?1 AND state IN ({from})"
            ),
            params![
                id,
                to.as_str(),
                reason.map(Reason::as_str),
                now.timestamp_millis()
            ],
        )?;
        if changed == 0 {
            return Ok(None);
        }
        let open = open_descendants(&transaction, &task)?;
        cancel_open(&transaction, &open, now)?;
        transaction.commit()?;
        Ok(Some(open))
    }
}
