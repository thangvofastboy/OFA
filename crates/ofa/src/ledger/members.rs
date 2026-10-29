//! What a company's members have been doing, for the activity chart: the
//! runs they still have open (dispatched for the company, not merged, and
//! touched recently, so the chart can say who is busy, and since when) and
//! how many runs each got merged lately. Runs left behind longer ago are not
//! counted as work.
use super::{Result, Store, StoredMeta, TimelineKind, store::meta_from_row};
use chrono::{DateTime, TimeZone, Utc};
use rusqlite::params;
use std::path::Path;

/// Open runs read at most, newest first.
const MAX_OPEN_RUNS: usize = 500;

/// A run a member still has open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OpenRun {
    pub(crate) stored: StoredMeta,
    /// Its first timeline entry, when it was dispatched; none before any.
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
        let mut statement = self.connection.prepare(
            "SELECT repo_uuid, branch, company, member_id, persona, routine, review_state, \
             worktree, host, \
             (SELECT MIN(at) FROM timeline t \
              WHERE t.repo_uuid = m.repo_uuid AND t.run_id = m.run_id) \
             FROM run_meta m WHERE company = ?1 AND member_id IS NOT NULL \
             AND review_state != 'merged' AND updated_at >= ?2 \
             ORDER BY updated_at DESC LIMIT ?3",
        )?;
        let rows = statement.query_map(
            params![slug, since.timestamp_millis(), MAX_OPEN_RUNS as i64],
            |row| {
                let started: Option<i64> = row.get(9)?;
                Ok(meta_from_row(row).map(|stored| OpenRun {
                    stored,
                    started: started.and_then(|at| Utc.timestamp_millis_opt(at).single()),
                }))
            },
        )?;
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
