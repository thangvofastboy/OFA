//! The ledger database. Every call blocks on disk I/O, so it runs on the
//! ledger worker, the background executor, or the command line, never on
//! the UI thread.
use super::{
    Entry, Error, NewEntry, Query, Result, ReviewState, RunMeta, Subject,
    migrate::{self, SCHEMA_VERSION},
    review::{ReviewEvent, transition},
    timeline::{KEEP_PER_RUN, MAX_PAYLOAD_BYTES, MAX_ROWS, PRUNE_SLACK, TimelineKind},
};
use chrono::{DateTime, Utc};
use rusqlite::{
    Connection, OpenFlags, OptionalExtension, Row, Transaction, TransactionBehavior, params,
};
use std::{fs, io, path::Path, time::Duration};
use uuid::Uuid;

/// How long a write waits for another connection's transaction, such as a
/// command-line read holding the file.
const BUSY_TIMEOUT: Duration = Duration::from_secs(5);

/// A run's metadata as stored, with its review state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StoredMeta {
    pub(crate) repo: Uuid,
    pub(crate) meta: RunMeta,
    pub(crate) review: ReviewState,
}

pub(crate) struct Store {
    pub(super) connection: Connection,
}

impl Store {
    /// Opens `path` for writing, creating it and its directory when missing,
    /// and migrates it.
    pub(crate) fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| Error::Prepare {
                path: parent.to_owned(),
                source,
            })?;
        }
        create_private(path).map_err(|source| Error::Prepare {
            path: path.to_owned(),
            source,
        })?;
        let mut connection = Connection::open(path)?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        connection.pragma_update(None, "temp_store", "MEMORY")?;
        connection.pragma_update(None, "cache_size", -8000)?;
        connection.pragma_update(None, "wal_autocheckpoint", 1000)?;
        migrate::migrate(&mut connection, path)?;
        Ok(Self { connection })
    }

    /// Opens `path` to read, or `None` when nothing was recorded yet.
    pub(crate) fn open_read(path: &Path) -> Result<Option<Self>> {
        if !path.exists() {
            return Ok(None);
        }
        let connection = Connection::open_with_flags(
            path,
            OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        connection.busy_timeout(BUSY_TIMEOUT)?;
        connection.pragma_update(None, "query_only", "ON")?;
        connection.pragma_update(None, "temp_store", "MEMORY")?;
        connection.pragma_update(None, "cache_size", -4000)?;
        let found = migrate::user_version(&connection)?;
        if found > SCHEMA_VERSION {
            return Err(Error::NewerSchema {
                path: path.to_owned(),
                found,
                known: SCHEMA_VERSION,
            });
        }
        // A file the worker created but has not migrated yet has no tables.
        if found < SCHEMA_VERSION {
            return Ok(None);
        }
        Ok(Some(Self { connection }))
    }

    /// Records `meta` for a run, keeping its review state when it is known.
    pub(crate) fn save_meta(&mut self, repo: Uuid, run: &str, meta: &RunMeta) -> Result<()> {
        save_meta(&self.connection, repo, run, meta, Utc::now())
    }

    /// Appends `entry` to `subject`'s timeline, with `meta` first when given,
    /// in one transaction. Returns the entry's sequence number, or `None`
    /// when a branch names no known run. A review event the entry carries
    /// moves the run's review state when [`transition`] allows it.
    pub(crate) fn append(
        &mut self,
        subject: &Subject,
        entry: &NewEntry,
        meta: Option<&RunMeta>,
    ) -> Result<Option<i64>> {
        let payload = serde_json::to_string(&entry.payload).map_err(|source| Error::Json {
            column: "payload_json",
            source,
        })?;
        if payload.len() > MAX_PAYLOAD_BYTES {
            return Err(Error::PayloadTooLarge {
                size: payload.len(),
                limit: MAX_PAYLOAD_BYTES,
            });
        }
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let (repo, run) = match subject {
            Subject::Run { repo, run } => (*repo, run.clone()),
            Subject::Branch { repo, branch } => match run_on_branch(&transaction, *repo, branch)? {
                Some(run) => (*repo, run),
                None => return Ok(None),
            },
        };
        if let Some(meta) = meta {
            save_meta(&transaction, repo, &run, meta, entry.at)?;
        }
        let repo_text = repo.hyphenated().to_string();
        let seq = {
            let mut insert = transaction.prepare_cached(
                "INSERT INTO timeline (repo_uuid, run_id, at, kind, actor, payload_json) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            )?;
            insert.execute(params![
                repo_text,
                run,
                entry.at.timestamp_millis(),
                entry.kind.as_str(),
                entry.actor,
                payload
            ])?;
            transaction.last_insert_rowid()
        };
        // A run's start is its oldest entry, kept once known so pruning
        // never moves it; the entries may have come before its metadata.
        {
            let mut start = transaction.prepare_cached(
                "UPDATE run_meta SET started_at = (SELECT MIN(at) FROM timeline \
                 WHERE repo_uuid = ?1 AND run_id = ?2) \
                 WHERE repo_uuid = ?1 AND run_id = ?2 AND started_at IS NULL",
            )?;
            start.execute(params![repo_text, run])?;
        }
        // Bounded per run: everything older than the newest KEEP_PER_RUN,
        // once the run may hold more than PRUNE_SLACK past them. Its ids
        // lie between its oldest and `seq`, so a narrower span cannot.
        let oldest: i64 = transaction
            .prepare_cached("SELECT MIN(id) FROM timeline WHERE repo_uuid = ?1 AND run_id = ?2")?
            .query_row(params![repo_text, run], |row| row.get(0))?;
        if seq.saturating_sub(oldest) >= (KEEP_PER_RUN + PRUNE_SLACK) as i64 {
            let mut prune = transaction.prepare_cached(
                "DELETE FROM timeline WHERE repo_uuid = ?1 AND run_id = ?2 AND id <= \
                 (SELECT id FROM timeline WHERE repo_uuid = ?1 AND run_id = ?2 \
                  ORDER BY id DESC LIMIT 1 OFFSET ?3)",
            )?;
            prune.execute(params![repo_text, run, KEEP_PER_RUN as i64])?;
        }
        if let Some(event) = ReviewEvent::of(entry.kind, &entry.payload) {
            advance(&transaction, &repo_text, &run, event)?;
        }
        transaction.commit()?;
        Ok(Some(seq))
    }

    /// The entries `query` selects, oldest first, at most [`MAX_ROWS`].
    pub(crate) fn timeline(&self, query: &Query) -> Result<Vec<Entry>> {
        let limit = query.limit.clamp(1, MAX_ROWS) as i64;
        let repo = query.repo.map(|repo| repo.hyphenated().to_string());
        let columns = "id, repo_uuid, run_id, at, kind, actor, payload_json";
        let (mut entries, newest) = match (repo.as_deref(), query.after) {
            (Some(repo), Some(after)) => {
                let mut statement = self.connection.prepare_cached(&format!(
                    "SELECT {columns} FROM timeline \
                     WHERE repo_uuid = ?1 AND run_id = ?2 AND id > ?3 \
                     ORDER BY id ASC LIMIT ?4"
                ))?;
                let rows = statement.query_map(params![repo, query.run, after, limit], |row| {
                    Ok(entry_from_row(row))
                })?;
                (rows.map(|row| row?).collect::<Result<Vec<_>>>()?, false)
            }
            (Some(repo), None) => {
                let mut statement = self.connection.prepare_cached(&format!(
                    "SELECT {columns} FROM timeline \
                     WHERE repo_uuid = ?1 AND run_id = ?2 \
                     ORDER BY id DESC LIMIT ?3"
                ))?;
                let rows = statement.query_map(params![repo, query.run, limit], |row| {
                    Ok(entry_from_row(row))
                })?;
                (rows.map(|row| row?).collect::<Result<Vec<_>>>()?, true)
            }
            (None, Some(after)) => {
                let mut statement = self.connection.prepare_cached(&format!(
                    "SELECT {columns} FROM timeline \
                     WHERE run_id = ?1 AND id > ?2 \
                     ORDER BY id ASC LIMIT ?3"
                ))?;
                let rows = statement.query_map(params![query.run, after, limit], |row| {
                    Ok(entry_from_row(row))
                })?;
                (rows.map(|row| row?).collect::<Result<Vec<_>>>()?, false)
            }
            (None, None) => {
                let mut statement = self.connection.prepare_cached(&format!(
                    "SELECT {columns} FROM timeline \
                     WHERE run_id = ?1 \
                     ORDER BY id DESC LIMIT ?2"
                ))?;
                let rows = statement
                    .query_map(params![query.run, limit], |row| Ok(entry_from_row(row)))?;
                (rows.map(|row| row?).collect::<Result<Vec<_>>>()?, true)
            }
        };
        if newest {
            entries.reverse();
        }
        Ok(entries)
    }

    /// A run's metadata, in `repo` or, without one, the newest in any.
    pub(crate) fn meta(&self, repo: Option<Uuid>, run: &str) -> Result<Option<StoredMeta>> {
        let repo = repo.map(|repo| repo.hyphenated().to_string());
        // An optional-repository OR forces a full scan even for an exact primary key.
        let selection = if repo.is_some() {
            "repo_uuid = ?2 AND run_id = ?1"
        } else {
            "run_id = ?1 ORDER BY updated_at DESC LIMIT 1"
        };
        let mut statement = self.connection.prepare_cached(&format!(
            "SELECT repo_uuid, branch, company, member_id, persona, routine, review_state, \
             worktree, host \
             FROM run_meta WHERE {selection}"
        ))?;
        let row = if let Some(repo) = repo {
            statement.query_row(params![run, repo], |row| Ok(meta_from_row(row)))
        } else {
            statement.query_row([run], |row| Ok(meta_from_row(row)))
        };
        row.optional()?.transpose()
    }
}

impl Store {
    /// The metadata of the run most recently dispatched on `branch` of
    /// `repo`, as a merge of that branch finds its run.
    pub(crate) fn meta_on_branch(&self, repo: Uuid, branch: &str) -> Result<Option<StoredMeta>> {
        let mut statement = self.connection.prepare_cached(
            "SELECT repo_uuid, branch, company, member_id, persona, routine, review_state, \
             worktree, host \
             FROM run_meta WHERE repo_uuid = ?1 AND branch = ?2 \
             ORDER BY updated_at DESC LIMIT 1",
        )?;
        statement
            .query_row(params![repo.hyphenated().to_string(), branch], |row| {
                Ok(meta_from_row(row))
            })
            .optional()?
            .transpose()
    }
}

fn save_meta(
    connection: &Connection,
    repo: Uuid,
    run: &str,
    meta: &RunMeta,
    at: DateTime<Utc>,
) -> Result<()> {
    let mut statement = connection.prepare_cached(
        "INSERT INTO run_meta (repo_uuid, run_id, branch, company, member_id, persona, \
         routine, worktree, host, updated_at, started_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, \
         (SELECT MIN(at) FROM timeline WHERE repo_uuid = ?1 AND run_id = ?2)) \
         ON CONFLICT(repo_uuid, run_id) DO UPDATE SET branch = excluded.branch, \
         company = excluded.company, member_id = excluded.member_id, \
         persona = excluded.persona, routine = excluded.routine, \
         worktree = COALESCE(excluded.worktree, run_meta.worktree), \
         host = CASE WHEN excluded.worktree IS NULL THEN run_meta.host ELSE excluded.host END, \
         updated_at = excluded.updated_at",
    )?;
    statement.execute(params![
        repo.hyphenated().to_string(),
        run,
        meta.branch,
        meta.company,
        meta.member_id,
        meta.persona,
        meta.routine,
        meta.worktree,
        meta.host,
        at.timestamp_millis(),
    ])?;
    Ok(())
}

fn run_on_branch(
    transaction: &Transaction<'_>,
    repo: Uuid,
    branch: &str,
) -> Result<Option<String>> {
    let mut statement = transaction.prepare_cached(
        "SELECT run_id FROM run_meta WHERE repo_uuid = ?1 AND branch = ?2 \
         ORDER BY updated_at DESC LIMIT 1",
    )?;
    Ok(statement
        .query_row(params![repo.hyphenated().to_string(), branch], |row| {
            row.get(0)
        })
        .optional()?)
}

/// Moves a known run's review state by `event`. A refused transition, such
/// as a merge nobody approved here, leaves the state as it was: the entry
/// itself still records what happened.
fn advance(transaction: &Transaction<'_>, repo: &str, run: &str, event: ReviewEvent) -> Result<()> {
    let mut select = transaction
        .prepare_cached("SELECT review_state FROM run_meta WHERE repo_uuid = ?1 AND run_id = ?2")?;
    let stored: Option<String> = select
        .query_row(params![repo, run], |row| row.get(0))
        .optional()?;
    let Some(stored) = stored else {
        return Ok(());
    };
    let from = review_state(stored)?;
    match transition(from, event) {
        Ok(to) => {
            let mut update = transaction.prepare_cached(
                "UPDATE run_meta SET review_state = ?3 WHERE repo_uuid = ?1 AND run_id = ?2",
            )?;
            update.execute(params![repo, run, to.as_str()])?;
        }
        Err(refused) => tracing::debug!(%refused, run, "Review state unchanged"),
    }
    Ok(())
}

fn review_state(stored: String) -> Result<ReviewState> {
    ReviewState::parse(&stored).ok_or(Error::Unknown {
        column: "review_state",
        value: stored,
    })
}

fn parse_uuid(value: String) -> Result<Uuid> {
    Uuid::parse_str(&value).map_err(|_| Error::Unknown {
        column: "repo_uuid",
        value,
    })
}

fn entry_from_row(row: &Row<'_>) -> Result<Entry> {
    let kind: String = row.get(4)?;
    let payload: String = row.get(6)?;
    Ok(Entry {
        seq: row.get(0)?,
        repo: parse_uuid(row.get(1)?)?,
        run: row.get(2)?,
        at: DateTime::from_timestamp_millis(row.get(3)?).unwrap_or_default(),
        kind: TimelineKind::parse(&kind).ok_or(Error::Unknown {
            column: "kind",
            value: kind,
        })?,
        actor: row.get(5)?,
        payload: serde_json::from_str(&payload).map_err(|source| Error::Json {
            column: "payload_json",
            source,
        })?,
    })
}

pub(super) fn meta_from_row(row: &Row<'_>) -> Result<StoredMeta> {
    Ok(StoredMeta {
        repo: parse_uuid(row.get(0)?)?,
        meta: RunMeta {
            branch: row.get(1)?,
            company: row.get(2)?,
            host: row.get(8)?,
            member_id: row.get(3)?,
            persona: row.get(4)?,
            routine: row.get(5)?,
            worktree: row.get(7)?,
        },
        review: review_state(row.get(6)?)?,
    })
}

/// Creates the file readable by its owner alone, since timelines quote
/// prompts; an existing file is left as it is.
#[cfg(unix)]
fn create_private(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    match fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
    {
        Ok(_) => Ok(()),
        Err(error) if error.kind() == io::ErrorKind::AlreadyExists => Ok(()),
        Err(error) => Err(error),
    }
}

#[cfg(not(unix))]
fn create_private(_: &Path) -> io::Result<()> {
    Ok(())
}
