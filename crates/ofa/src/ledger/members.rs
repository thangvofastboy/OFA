//! What a company's members have been doing, for the activity chart: the
//! runs they still have open (dispatched for the company, not merged, and
//! touched recently, so the chart can say who is busy, and since when) and
//! how many runs each got merged lately. Runs left behind longer ago are not
//! counted as work. The workflow board also lists the runs merged lately.
use super::{Result, Store, StoredMeta, TimelineKind, store::meta_from_row};
use chrono::{DateTime, TimeZone, Utc};
use rusqlite::params;
use std::path::Path;

/// Open runs read at most, newest first.
const MAX_OPEN_RUNS: usize = 500;
/// Merged runs read at most, newest first.
const MAX_MERGED_RUNS: usize = 100;

/// A run a member still has open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OpenRun {
    /// Its id in its repository, `stored.repo`.
    pub(crate) run: String,
    pub(crate) stored: StoredMeta,
    /// Its first timeline entry, when it was dispatched, as recorded then;
    /// none before any.
    pub(crate) started: Option<DateTime<Utc>>,
}

impl Store {
    /// The company `slug`'s runs with a member that are not merged and
    /// were updated from `since`, newest first.
    pub(crate) fn company_open_runs(
        &self,
        slug: &str,
        since: DateTime<Utc>,
    ) -> Result<Vec<OpenRun>> {
        self.company_runs(
            "review_state != 'merged' AND updated_at >= ?2",
            params![slug, since.timestamp_millis(), MAX_OPEN_RUNS as i64],
        )
    }

    /// The company `slug`'s runs with a member merged from `since`, newest
    /// first, at most [`MAX_MERGED_RUNS`].
    pub(crate) fn company_merged_runs(
        &self,
        slug: &str,
        since: DateTime<Utc>,
    ) -> Result<Vec<OpenRun>> {
        self.company_runs(
            "review_state = 'merged' AND EXISTS (SELECT 1 FROM timeline t \
             WHERE t.repo_uuid = m.repo_uuid AND t.run_id = m.run_id \
             AND t.kind = ?4 AND t.at >= ?2)",
            params![
                slug,
                since.timestamp_millis(),
                MAX_MERGED_RUNS as i64,
                TimelineKind::Merged.as_str()
            ],
        )
    }

    /// The company's (`?1`) runs with a member that `filter` keeps, newest
    /// first, at most `?3`.
    fn company_runs(&self, filter: &str, values: impl rusqlite::Params) -> Result<Vec<OpenRun>> {
        let mut statement = self.connection.prepare(&format!(
            "SELECT repo_uuid, branch, company, member_id, persona, routine, review_state, \
             worktree, host, \
             COALESCE(started_at, (SELECT MIN(at) FROM timeline t \
              WHERE t.repo_uuid = m.repo_uuid AND t.run_id = m.run_id)), run_id \
             FROM run_meta m WHERE company = ?1 AND member_id IS NOT NULL AND {filter} \
             ORDER BY updated_at DESC LIMIT ?3"
        ))?;
        let rows = statement.query_map(values, |row| {
            let started: Option<i64> = row.get(9)?;
            let run: String = row.get(10)?;
            Ok(meta_from_row(row).map(|stored| OpenRun {
                run,
                stored,
                started: started.and_then(|at| Utc.timestamp_millis_opt(at).single()),
            }))
        })?;
        rows.map(|row| row?).collect()
    }

    /// How many runs of the company `slug` each member got merged from
    /// `since`, by member id, in id order.
    pub(crate) fn company_merged_counts(
        &self,
        slug: &str,
        since: DateTime<Utc>,
    ) -> Result<Vec<(String, usize)>> {
        let mut statement = self.connection.prepare(
            "SELECT member_id, COUNT(*) FROM run_meta m \
             WHERE company = ?1 AND member_id IS NOT NULL AND review_state = 'merged' \
             AND EXISTS (SELECT 1 FROM timeline t WHERE t.repo_uuid = m.repo_uuid \
                         AND t.run_id = m.run_id AND t.kind = ?2 AND t.at >= ?3) \
             GROUP BY member_id ORDER BY member_id",
        )?;
        let rows = statement.query_map(
            params![
                slug,
                TimelineKind::Merged.as_str(),
                since.timestamp_millis()
            ],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?)),
        )?;
        rows.map(|row| {
            let (member, count) = row?;
            Ok((member, usize::try_from(count).unwrap_or_default()))
        })
        .collect()
    }
}

/// [`Store::company_open_runs`] of the ledger at `path`; none when it does
/// not exist yet. Blocks.
pub(crate) fn read_company_open_runs(
    path: &Path,
    slug: &str,
    since: DateTime<Utc>,
) -> Result<Vec<OpenRun>> {
    match Store::open_read(path)? {
        Some(store) => store.company_open_runs(slug, since),
        None => Ok(Vec::new()),
    }
}

/// [`Store::company_merged_runs`] of the ledger at `path`; none when it
/// does not exist yet. Blocks.
pub(crate) fn read_company_merged_runs(
    path: &Path,
    slug: &str,
    since: DateTime<Utc>,
) -> Result<Vec<OpenRun>> {
    match Store::open_read(path)? {
        Some(store) => store.company_merged_runs(slug, since),
        None => Ok(Vec::new()),
    }
}

/// [`Store::company_merged_counts`] of the ledger at `path`; none when it
/// does not exist yet. Blocks.
pub(crate) fn read_company_merged_counts(
    path: &Path,
    slug: &str,
    since: DateTime<Utc>,
) -> Result<Vec<(String, usize)>> {
    match Store::open_read(path)? {
        Some(store) => store.company_merged_counts(slug, since),
        None => Ok(Vec::new()),
    }
}
