//! Token use and estimated spend in the ledger: the samples the cost scanner
//! records, where it got to in each transcript, and the sums every reader
//! asks for. Like the rest of [`Store`], every call blocks on disk I/O.
use super::{Error, Result, Store};
use chrono::{DateTime, Utc};
use rusqlite::{OptionalExtension, Row, params};
use serde::Serialize;
use std::collections::HashMap;
use uuid::Uuid;

/// The most run worktrees attribution considers, newest first.
const MAX_WORKTREES: usize = 5000;

/// Tokens of one kind of use; input excludes cached input.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct Tokens {
    pub(crate) input: u64,
    pub(crate) output: u64,
    pub(crate) cache_read: u64,
    pub(crate) cache_write: u64,
}

impl Tokens {
    pub(crate) fn total(&self) -> u64 {
        self.input
            .saturating_add(self.output)
            .saturating_add(self.cache_read)
            .saturating_add(self.cache_write)
    }
}

/// One model response's use, on its way into the ledger. `dedupe_key`
/// names the response, so seeing it again, in a later read or another
/// transcript, keeps the larger counts instead of adding them twice.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CostSample {
    pub(crate) source: &'static str,
    pub(crate) dedupe_key: String,
    pub(crate) at: DateTime<Utc>,
    pub(crate) model: String,
    pub(crate) cwd: Option<String>,
    /// The SSH destination whose transcript held it; `None` for this
    /// machine.
    pub(crate) host: Option<String>,
    /// The repository the sample's working directory belongs to, if known.
    pub(crate) repo: Option<Uuid>,
    /// The run it was attributed to, if any.
    pub(crate) run: Option<String>,
    pub(crate) tokens: Tokens,
    pub(crate) cost_micro_usd: i64,
}

/// Where a scan of one transcript got to: the byte offset after the last
/// whole line read, the file's modification time then, and whatever the
/// format carries from line to line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Cursor {
    pub(crate) offset: u64,
    pub(crate) modified_at: Option<i64>,
    pub(crate) state: Option<String>,
}

/// A dispatched run's checkout, on this machine or on one remote host.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Worktree {
    pub(crate) repo: Uuid,
    pub(crate) run: String,
    pub(crate) path: String,
}

/// Which samples a sum covers. `run` of `Some("")` selects the samples no
/// run was attributed; `host` of `None` covers every machine.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct CostFilter {
    pub(crate) host: Option<HostScope>,
    pub(crate) repo: Option<Uuid>,
    pub(crate) run: Option<String>,
    pub(crate) since: Option<DateTime<Utc>>,
}

/// Which machine's transcripts a sum covers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum HostScope {
    /// This machine's own transcripts.
    Local,
    /// Those read on one SSH destination.
    Remote(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct CostTotals {
    pub(crate) tokens: Tokens,
    pub(crate) cost_micro_usd: i64,
    pub(crate) samples: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct ModelCost {
    pub(crate) model: String,
    #[serde(flatten)]
    pub(crate) totals: CostTotals,
}

/// One run's sum; both `None` for the samples no run or repository claims.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct RunCost {
    /// The SSH destination the samples were read on; `None` for this
    /// machine.
    pub(crate) host: Option<String>,
    pub(crate) repo: Option<Uuid>,
    pub(crate) run: Option<String>,
    pub(crate) branch: Option<String>,
    #[serde(flatten)]
    pub(crate) totals: CostTotals,
}

const SUMS: &str = "COALESCE(SUM(input_tokens), 0), COALESCE(SUM(output_tokens), 0), \
     COALESCE(SUM(cache_read_tokens), 0), COALESCE(SUM(cache_write_tokens), 0), \
     COALESCE(SUM(cost_micro_usd), 0), COUNT(*)";
// `at >= COALESCE(..)` rather than `?3 IS NULL OR ..` so `cost_samples_at_idx` serves the 60s spend poll.
const FILTER: &str = "(?1 IS NULL OR repo_uuid = ?1) AND (?2 IS NULL OR run_id = ?2) \
     AND at >= COALESCE(?3, -9223372036854775808) \
     AND (?4 IS NULL OR (?4 = '' AND host IS NULL) OR host = ?4)";

impl Store {
    /// Every transcript's cursor, by path.
    pub(crate) fn cursors(&self) -> Result<HashMap<String, Cursor>> {
        let mut statement = self
            .connection
            .prepare_cached("SELECT path, offset, modified_at, state_json FROM scan_cursor")?;
        let rows = statement.query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                Cursor {
                    offset: u64::try_from(row.get::<_, i64>(1)?).unwrap_or(0),
                    modified_at: row.get(2)?,
                    state: row.get(3)?,
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Records `samples` and moves `cursors` on in one transaction, so a
    /// crash never counts a line twice or skips one. Returns how many
    /// samples were new.
    pub(crate) fn record_scan(
        &mut self,
        samples: &[CostSample],
        cursors: &[(String, Cursor)],
    ) -> Result<usize> {
        let transaction = self
            .connection
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let mut added = 0;
        {
            let mut exists =
                transaction.prepare_cached("SELECT 1 FROM cost_samples WHERE dedupe_key = ?1")?;
            let mut upsert = transaction.prepare_cached(
                "INSERT INTO cost_samples (repo_uuid, run_id, at, model, input_tokens, \
                 output_tokens, cache_read_tokens, cache_write_tokens, cost_micro_usd, source, \
                 cwd, dedupe_key, host) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13) \
                 ON CONFLICT(dedupe_key) DO UPDATE SET \
                 input_tokens = MAX(input_tokens, excluded.input_tokens), \
                 output_tokens = MAX(output_tokens, excluded.output_tokens), \
                 cache_read_tokens = MAX(cache_read_tokens, excluded.cache_read_tokens), \
                 cache_write_tokens = MAX(cache_write_tokens, excluded.cache_write_tokens), \
                 cost_micro_usd = MAX(cost_micro_usd, excluded.cost_micro_usd)",
            )?;
            for sample in samples {
                if exists
                    .query_row([&sample.dedupe_key], |_| Ok(()))
                    .optional()?
                    .is_none()
                {
                    added += 1;
                }
                upsert.execute(params![
                    sample
                        .repo
                        .map(|repo| repo.hyphenated().to_string())
                        .unwrap_or_default(),
                    sample.run.as_deref().unwrap_or_default(),
                    sample.at.timestamp_millis(),
                    sample.model,
                    count(sample.tokens.input),
                    count(sample.tokens.output),
                    count(sample.tokens.cache_read),
                    count(sample.tokens.cache_write),
                    sample.cost_micro_usd,
                    sample.source,
                    sample.cwd,
                    sample.dedupe_key,
                    sample.host,
                ])?;
            }
            let mut cursor = transaction.prepare_cached(
                "INSERT INTO scan_cursor (path, offset, modified_at, updated_at, state_json) \
                 VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT(path) DO UPDATE SET \
                 offset = excluded.offset, modified_at = excluded.modified_at, \
                 updated_at = excluded.updated_at, state_json = excluded.state_json",
            )?;
            let now = Utc::now().timestamp_millis();
            for (path, at) in cursors {
                cursor.execute(params![
                    path,
                    count(at.offset),
                    at.modified_at,
                    now,
                    at.state
                ])?;
            }
        }
        transaction.commit()?;
        Ok(added)
    }

    /// The checkouts of dispatched runs on this machine, newest first.
    pub(crate) fn worktrees(&self) -> Result<Vec<Worktree>> {
        self.worktrees_on(None)
    }

    /// The checkouts of dispatched runs on `host`, an SSH destination, or
    /// on this machine for `None`; newest first.
    pub(crate) fn worktrees_on(&self, host: Option<&str>) -> Result<Vec<Worktree>> {
        let map_row = |row: &Row<'_>| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        };
        let collected: Vec<(String, String, String)> = match host {
            Some(host) => {
                let mut statement = self.connection.prepare_cached(
                    "SELECT repo_uuid, run_id, worktree FROM run_meta \
                     WHERE worktree IS NOT NULL AND host = ?2 \
                     ORDER BY updated_at DESC LIMIT ?1",
                )?;
                let rows = statement.query_map(params![MAX_WORKTREES as i64, host], map_row)?;
                rows.collect::<rusqlite::Result<_>>()?
            }
            None => {
                let mut statement = self.connection.prepare_cached(
                    "SELECT repo_uuid, run_id, worktree FROM run_meta \
                     WHERE worktree IS NOT NULL AND host IS NULL \
                     ORDER BY updated_at DESC LIMIT ?1",
                )?;
                let rows = statement.query_map(params![MAX_WORKTREES as i64], map_row)?;
                rows.collect::<rusqlite::Result<_>>()?
            }
        };
        collected
            .into_iter()
            .map(|(repo, run, path)| {
                Ok(Worktree {
                    repo: parse_repo(repo)?,
                    run,
                    path,
                })
            })
            .collect()
    }

    /// Working directories of samples no run claims yet, read on `host`
    /// (this machine for `None`), at most `limit`.
    pub(crate) fn unattributed_cwds(
        &self,
        host: Option<&str>,
        limit: usize,
    ) -> Result<Vec<String>> {
        match host {
            Some(host) => {
                let mut statement = self.connection.prepare_cached(
                    "SELECT DISTINCT cwd FROM cost_samples WHERE run_id = '' AND cwd IS NOT NULL \
                     AND host = ?2 LIMIT ?1",
                )?;
                let rows = statement.query_map(params![limit as i64, host], |row| row.get(0))?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            }
            None => {
                let mut statement = self.connection.prepare_cached(
                    "SELECT DISTINCT cwd FROM cost_samples WHERE run_id = '' AND cwd IS NOT NULL \
                     AND host IS NULL LIMIT ?1",
                )?;
                let rows = statement.query_map(params![limit as i64], |row| row.get(0))?;
                Ok(rows.collect::<rusqlite::Result<_>>()?)
            }
        }
    }

    /// Gives `worktree`'s run the unattributed samples recorded in `cwd` on
    /// `host`, for lines scanned before the run's dispatch was recorded.
    pub(crate) fn attribute_cwd(
        &mut self,
        host: Option<&str>,
        cwd: &str,
        worktree: &Worktree,
    ) -> Result<usize> {
        let repo = worktree.repo.hyphenated().to_string();
        match host {
            Some(host) => {
                let mut statement = self.connection.prepare_cached(
                    "UPDATE cost_samples SET repo_uuid = ?2, run_id = ?3 \
                     WHERE run_id = '' AND cwd = ?1 AND host = ?4",
                )?;
                Ok(statement.execute(params![cwd, repo, worktree.run, host])?)
            }
            None => {
                let mut statement = self.connection.prepare_cached(
                    "UPDATE cost_samples SET repo_uuid = ?2, run_id = ?3 \
                     WHERE run_id = '' AND cwd = ?1 AND host IS NULL",
                )?;
                Ok(statement.execute(params![cwd, repo, worktree.run])?)
            }
        }
    }

    /// The SSH destinations of runs dispatched or active since `since`, the
    /// most recently active first, at most `limit`: the hosts worth asking
    /// for their transcripts.
    pub(crate) fn remote_hosts(&self, since: DateTime<Utc>, limit: usize) -> Result<Vec<String>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT host, MAX(active) AS last FROM (SELECT m.host AS host, \
             MAX(m.updated_at, COALESCE((SELECT MAX(t.at) FROM timeline t \
             WHERE t.repo_uuid = m.repo_uuid AND t.run_id = m.run_id), 0)) AS active \
             FROM run_meta m WHERE m.host IS NOT NULL AND m.worktree IS NOT NULL) \
             GROUP BY host HAVING last >= ?1 ORDER BY last DESC LIMIT ?2",
        )?;
        let rows = statement.query_map(params![since.timestamp_millis(), limit as i64], |row| {
            row.get(0)
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub(crate) fn cost_totals(&self, filter: &CostFilter) -> Result<CostTotals> {
        let mut statement = self
            .connection
            .prepare_cached(&format!("SELECT {SUMS} FROM cost_samples WHERE {FILTER}"))?;
        Ok(statement.query_row(filter_params(filter), |row| totals(row, 0))?)
    }

    /// The samples of runs dispatched for the company `slug`, from `since`.
    pub(crate) fn company_cost(&self, slug: &str, since: DateTime<Utc>) -> Result<CostTotals> {
        let mut statement = self.connection.prepare_cached(&format!(
            "SELECT {SUMS} FROM cost_samples c JOIN run_meta m \
             ON m.repo_uuid = c.repo_uuid AND m.run_id = c.run_id \
             WHERE m.company = ?1 AND c.at >= ?2"
        ))?;
        Ok(
            statement.query_row(params![slug, since.timestamp_millis()], |row| {
                totals(row, 0)
            })?,
        )
    }

    /// What each member's runs for the company `slug` spent from `since`, as
    /// member and micro-USD; runs without a member are left out.
    pub(crate) fn company_member_costs(
        &self,
        slug: &str,
        since: DateTime<Utc>,
    ) -> Result<Vec<(String, i64)>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT m.member_id, COALESCE(SUM(c.cost_micro_usd), 0) \
             FROM cost_samples c JOIN run_meta m \
             ON m.repo_uuid = c.repo_uuid AND m.run_id = c.run_id \
             WHERE m.company = ?1 AND m.member_id IS NOT NULL AND c.at >= ?2 \
             GROUP BY m.member_id",
        )?;
        let rows = statement.query_map(params![slug, since.timestamp_millis()], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// What each run dispatched for the company `slug` spent in all, most
    /// expensive first, at most `limit`, as repository, run, and micro-USD.
    pub(crate) fn company_run_costs(
        &self,
        slug: &str,
        limit: usize,
    ) -> Result<Vec<(Uuid, String, i64)>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT c.repo_uuid, c.run_id, COALESCE(SUM(c.cost_micro_usd), 0) AS spent \
             FROM cost_samples c JOIN run_meta m \
             ON m.repo_uuid = c.repo_uuid AND m.run_id = c.run_id \
             WHERE m.company = ?1 GROUP BY c.repo_uuid, c.run_id \
             ORDER BY spent DESC LIMIT ?2",
        )?;
        let rows = statement.query_map(params![slug, count(limit as u64)], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?,
            ))
        })?;
        rows.map(|row| {
            let (repo, run, micro) = row?;
            Ok((parse_repo(repo)?, run, micro))
        })
        .collect()
    }

    /// Sums per model, most expensive first, at most `limit`.
    pub(crate) fn cost_by_model(
        &self,
        filter: &CostFilter,
        limit: usize,
    ) -> Result<Vec<ModelCost>> {
        let mut statement = self.connection.prepare_cached(&format!(
            "SELECT model, {SUMS} FROM cost_samples WHERE {FILTER} GROUP BY model \
             ORDER BY 6 DESC, model LIMIT ?5"
        ))?;
        let rows = statement.query_map(filter_limit_params(filter, limit), |row| {
            Ok(ModelCost {
                model: row.get(0)?,
                totals: totals(row, 1)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Sums per run, with the run's branch, most expensive first, at most
    /// `limit`. Samples no run claims are summed per repository.
    pub(crate) fn cost_by_run(&self, filter: &CostFilter, limit: usize) -> Result<Vec<RunCost>> {
        let mut statement = self.connection.prepare_cached(&format!(
            "SELECT c.repo_uuid, c.run_id, \
             (SELECT branch FROM run_meta m WHERE m.repo_uuid = c.repo_uuid \
              AND m.run_id = c.run_id), c.host, {SUMS} \
             FROM cost_samples c WHERE {FILTER} GROUP BY c.repo_uuid, c.run_id, c.host \
             ORDER BY 9 DESC LIMIT ?5"
        ))?;
        let rows = statement.query_map(filter_limit_params(filter, limit), |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<String>>(2)?,
                row.get::<_, Option<String>>(3)?,
                totals(row, 4)?,
            ))
        })?;
        rows.map(|row| {
            let (repo, run, branch, host, totals) = row?;
            Ok(RunCost {
                host,
                repo: (!repo.is_empty()).then(|| parse_repo(repo)).transpose()?,
                run: (!run.is_empty()).then_some(run),
                branch,
                totals,
            })
        })
        .collect()
    }
}

fn filter_params(filter: &CostFilter) -> impl rusqlite::Params + '_ {
    (
        filter.repo.map(|repo| repo.hyphenated().to_string()),
        filter.run.as_deref(),
        filter.since.map(|since| since.timestamp_millis()),
        filter.host.as_ref().map(|host| match host {
            HostScope::Local => "",
            HostScope::Remote(host) => host.as_str(),
        }),
    )
}

fn filter_limit_params(filter: &CostFilter, limit: usize) -> impl rusqlite::Params + '_ {
    (
        filter.repo.map(|repo| repo.hyphenated().to_string()),
        filter.run.as_deref(),
        filter.since.map(|since| since.timestamp_millis()),
        filter.host.as_ref().map(|host| match host {
            HostScope::Local => "",
            HostScope::Remote(host) => host.as_str(),
        }),
        count(limit as u64),
    )
}

fn totals(row: &Row<'_>, first: usize) -> rusqlite::Result<CostTotals> {
    let tokens = |index: usize| -> rusqlite::Result<u64> {
        Ok(u64::try_from(row.get::<_, i64>(first + index)?).unwrap_or(0))
    };
    Ok(CostTotals {
        tokens: Tokens {
            input: tokens(0)?,
            output: tokens(1)?,
            cache_read: tokens(2)?,
            cache_write: tokens(3)?,
        },
        cost_micro_usd: row.get(first + 4)?,
        samples: tokens(5)?,
    })
}

/// A count as SQLite stores it; no real count reaches `i64::MAX`.
fn count(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn parse_repo(value: String) -> Result<Uuid> {
    Uuid::parse_str(&value).map_err(|_| Error::Unknown {
        column: "repo_uuid",
        value,
    })
}
