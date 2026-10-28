//! The runs a company's members still have open: dispatched for the
//! company, not merged, and touched recently, so the activity chart can say
//! who is busy. Runs left behind longer ago are not counted as work.
use super::{Result, Store, StoredMeta, store::meta_from_row};
use chrono::{DateTime, Utc};
use rusqlite::params;

/// Open runs read at most, newest first.
const MAX_OPEN_RUNS: usize = 500;

impl Store {
    /// The company `slug`'s runs with a member that are not merged and
    /// were updated from `since`, newest first.
    pub(crate) fn company_open_runs(
        &self,
        slug: &str,
        since: DateTime<Utc>,
    ) -> Result<Vec<StoredMeta>> {
        let mut statement = self.connection.prepare(
            "SELECT repo_uuid, branch, company, member_id, persona, routine, review_state, \
             worktree, host \
             FROM run_meta WHERE company = ?1 AND member_id IS NOT NULL \
             AND review_state != 'merged' AND updated_at >= ?2 \
             ORDER BY updated_at DESC LIMIT ?3",
        )?;
        let rows = statement.query_map(
            params![slug, since.timestamp_millis(), MAX_OPEN_RUNS as i64],
            |row| Ok(meta_from_row(row)),
        )?;
        rows.map(|row| row?).collect()
    }
}

/// [`Store::company_open_runs`] of the ledger at `path`; none when it does
/// not exist yet. Blocks.
pub(crate) fn read_company_open_runs(
    path: &std::path::Path,
    slug: &str,
    since: DateTime<Utc>,
) -> Result<Vec<StoredMeta>> {
    match Store::open_read(path)? {
        Some(store) => store.company_open_runs(slug, since),
        None => Ok(Vec::new()),
    }
}
