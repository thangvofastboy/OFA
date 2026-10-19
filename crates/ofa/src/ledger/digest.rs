//! What happened for a company since a moment: its runs' timeline entries
//! counted by kind, and its proposals still waiting.
use super::{ProposalStatus, Result, Store};
use chrono::{DateTime, Utc};
use rusqlite::params;

impl Store {
    /// The timeline entries of runs dispatched for the company `slug`, from
    /// `since`, counted by their stored kind.
    pub(crate) fn kind_counts(
        &self,
        slug: &str,
        since: DateTime<Utc>,
    ) -> Result<Vec<(String, i64)>> {
        let mut statement = self.connection.prepare(
            "SELECT t.kind, COUNT(*) FROM timeline t JOIN run_meta m \
             ON m.repo_uuid = t.repo_uuid AND m.run_id = t.run_id \
             WHERE m.company = ?1 AND t.at >= ?2 GROUP BY t.kind ORDER BY t.kind",
        )?;
        let rows = statement.query_map(params![slug, since.timestamp_millis()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// How many of the company `slug`'s proposals wait for the user, at
    /// most one read's worth.
    pub(crate) fn pending_proposals(&self, slug: &str) -> Result<usize> {
        Ok(self
            .proposals(slug, &[ProposalStatus::Pending], usize::MAX)?
            .len())
    }
}

/// What [`Store::kind_counts`] and [`Store::pending_proposals`] find in the
/// ledger at `path`; nothing when it does not exist yet. Blocks.
pub(crate) fn read_digest(
    path: &std::path::Path,
    slug: &str,
    since: DateTime<Utc>,
) -> Result<(Vec<(String, i64)>, usize)> {
    match Store::open_read(path)? {
        Some(store) => Ok((
            store.kind_counts(slug, since)?,
            store.pending_proposals(slug)?,
        )),
        None => Ok((Vec::new(), 0)),
    }
}
