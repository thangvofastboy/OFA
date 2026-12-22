//! A task's report, and what happens to its open sub-tasks. The report and
//! the sub-tasks' cancellation commit in one `BEGIN IMMEDIATE` transaction:
//! a spawn checks its parent is active in its own, so once the report lands
//! no sub-task can start under the reported task.
use super::{
    MAX_TEXT_BYTES, ReportStatus, Result, Store, TERMINAL_SQL, Task, TaskState, bounded,
    open_states, read_one, tree,
};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, TransactionBehavior, params};

/// What [`Store::close`] did.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Closed {
    /// The task was in none of the expected states; nothing changed.
    NotOpen,
    /// Nothing changed: these sub-tasks, oldest first, are still open.
    OpenChildren(Vec<i64>),
    /// Reported, after cancelling these open sub-tasks, as they were before
    /// (their panes still name their agents), oldest first.
    Reported(Vec<Task>),
}

impl Store {
    /// Stores task `id`'s report and moves it from any of `from` to the
    /// state `status` names, as one compare-and-set (terminal states in
    /// `from` are ignored), and in the same transaction deals with its open
    /// sub-tasks at any depth: with `cancel` they are cancelled, else the
    /// report is refused while any is open.
    pub(crate) fn close(
        &mut self,
        id: i64,
        from: &[TaskState],
        status: ReportStatus,
        text: &str,
        cancel: bool,
        now: DateTime<Utc>,
    ) -> Result<Closed> {
        bounded("report", text, MAX_TEXT_BYTES)?;
        let Some(from) = open_states(from, status.state()) else {
            return Ok(Closed::NotOpen);
        };
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let Some(task) = read_one(&transaction, id)? else {
            return Ok(Closed::NotOpen);
        };
        // Dropping the transaction on an early return undoes the report.
        if !write_report(&transaction, id, &from, status, text, now)? {
            return Ok(Closed::NotOpen);
        }
        let open = open_descendants(&transaction, &task)?;
        if !cancel && !open.is_empty() {
            return Ok(Closed::OpenChildren(
                open.iter().map(|child| child.id).collect(),
            ));
        }
        cancel_open(&transaction, &open, now)?;
        transaction.commit()?;
        Ok(Closed::Reported(open))
    }
}

/// Cancels each of `open` still open, clearing the reason it waited for.
pub(super) fn cancel_open(
    connection: &Connection,
    open: &[Task],
    now: DateTime<Utc>,
) -> Result<()> {
    for child in open {
        connection.execute(
            &format!(
                "UPDATE tasks SET state = ?2, reason = NULL, updated_at = ?3 \
                 WHERE id = ?1 AND state NOT IN ({TERMINAL_SQL})"
            ),
            params![
                child.id,
                TaskState::Cancelled.as_str(),
                now.timestamp_millis()
            ],
        )?;
    }
    Ok(())
}

/// The report's compare-and-set; `from` is an SQL list of open states.
fn write_report(
    connection: &Connection,
    id: i64,
    from: &str,
    status: ReportStatus,
    text: &str,
    now: DateTime<Utc>,
) -> Result<bool> {
    let changed = connection.execute(
        &format!(
            "UPDATE tasks SET state = ?2, report = ?3, report_status = ?4, updated_at = ?5 \
             WHERE id = ?1 AND state IN ({from})"
        ),
        params![
            id,
            status.state().as_str(),
            text,
            status.as_str(),
            now.timestamp_millis()
        ],
    )?;
    Ok(changed > 0)
}

/// `task`'s open sub-tasks at any depth, oldest first.
pub(super) fn open_descendants(connection: &Connection, task: &Task) -> Result<Vec<Task>> {
    let tree = tree(connection, task.root_id)?;
    let mut under = vec![task.id];
    let mut open = Vec::new();
    // Ids only grow, so a child always comes after its parent.
    for member in tree {
        if member
            .parent_id
            .is_some_and(|parent| under.contains(&parent))
        {
            under.push(member.id);
            if !member.state.is_terminal() {
                open.push(member);
            }
        }
    }
    Ok(open)
}
