//! Finished runs are not kept past their budget period (user decision
//! 2026-12-30): a run whose review reached merged is deleted, with its
//! metadata, timeline and cost samples, once nothing of it falls in a budget
//! period still open, so budgets and spend caps keep counting its spend
//! while it matters. Members' merged counts and a finished run's spend
//! history go with it. A merge nobody approved leaves the review state, and
//! the run, as it was.
//!
//! A task's run (`task-<id>`) is kept with its task: the tree's budget sums
//! its samples ([`Store::spend_of_runs`]) and the Tasks tab shows its
//! timeline.
use super::{Result, ReviewState, Store};
use chrono::{DateTime, Utc};
use rusqlite::{Connection, Transaction, TransactionBehavior, params};

/// Merged runs other than tasks' whose metadata, newest entry and newest
/// sample all come before `?3`.
const FINISHED: &str = "SELECT m.repo_uuid, m.run_id FROM run_meta m \
     WHERE m.review_state = ?1 AND m.run_id NOT GLOB ?2 AND m.updated_at < ?3 \
     AND COALESCE((SELECT MAX(t.at) FROM timeline t \
         WHERE t.repo_uuid = m.repo_uuid AND t.run_id = m.run_id), 0) < ?3 \
     AND COALESCE((SELECT MAX(c.at) FROM cost_samples c \
         WHERE c.repo_uuid = m.repo_uuid AND c.run_id = m.run_id), 0) < ?3";

/// Run ids of tasks, as `tasks::run_key` writes them.
const TASK_RUNS: &str = "task-*";

/// Every row of a run, by table; `run_meta` last.
const TABLES: [&str; 3] = ["timeline", "cost_samples", "run_meta"];

impl Store {
    /// Deletes every merged run whose last activity and spend all came
    /// before `before`, the start of the oldest budget period still open,
    /// and returns how many went. Looks without the write lock first, so
    /// finding none never waits on another writer.
    pub(crate) fn purge_finished_runs(&mut self, before: DateTime<Utc>) -> Result<usize> {
        let before = before.timestamp_millis();
        if finished(&self.connection, before)?.is_empty() {
            return Ok(0);
        }
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        // Read again under the lock: a run may have moved meanwhile.
        let runs = finished(&transaction, before)?;
        for (repo, run) in &runs {
            delete_run(&transaction, repo, run)?;
        }
        transaction.commit()?;
        reclaim(&self.connection)?;
        Ok(runs.len())
    }
}

/// The runs [`FINISHED`] selects for `before`, in milliseconds.
fn finished(connection: &Connection, before: i64) -> Result<Vec<(String, String)>> {
    let mut select = connection.prepare_cached(FINISHED)?;
    let rows = select.query_map(
        params![ReviewState::Merged.as_str(), TASK_RUNS, before],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

/// Deletes run `run` of repository `repo` from every table that keys it.
fn delete_run(transaction: &Transaction<'_>, repo: &str, run: &str) -> Result<()> {
    for table in TABLES {
        transaction
            .prepare_cached(&format!(
                "DELETE FROM {table} WHERE repo_uuid = ?1 AND run_id = ?2"
            ))?
            .execute(params![repo, run])?;
    }
    Ok(())
}

/// Gives freed pages back to the file only where that is cheap: a database
/// whose `auto_vacuum` is incremental. A full `VACUUM` would rewrite the
/// whole file and block every other connection, so none is ever run.
fn reclaim(connection: &Connection) -> Result<()> {
    let mode: i64 = connection.query_row("PRAGMA auto_vacuum", [], |row| row.get(0))?;
    // 2 is INCREMENTAL; 0 (NONE) and 1 (FULL) need nothing here.
    if mode == 2 {
        // It frees pages as it is stepped, so step it to the end.
        let mut vacuum = connection.prepare("PRAGMA incremental_vacuum")?;
        let mut steps = vacuum.query([])?;
        while steps.next()?.is_some() {}
    }
    Ok(())
}
