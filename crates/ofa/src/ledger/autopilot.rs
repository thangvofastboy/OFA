//! `autopilot_state` and `autopilot_proposals`: each company's autopilot
//! mode, and the queue of what its supervised autopilot proposed. A
//! proposal is only ever carried out after the user approves it in the app;
//! the queue records that decision and how carrying it out went.
//!
//! The ledger stores a proposal as bounded JSON with its de-duplication key
//! and leaves its shape to `crate::autopilot`, which writes and reads it.
use super::{Error, Result, Store};
use chrono::{DateTime, Utc};
use rusqlite::{OptionalExtension, Row, TransactionBehavior, params};
use serde::Serialize;

/// The most bytes of one proposal's JSON.
pub(crate) const MAX_PROPOSAL_BYTES: usize = 4096;
/// The most proposals one company has waiting at once.
pub(crate) const MAX_PENDING: usize = 64;
/// The most characters of a recorded outcome.
const MAX_OUTCOME_CHARS: usize = 400;
/// The longest de-duplication key kept.
const MAX_KEY_CHARS: usize = 512;
/// Proposals kept per company; the oldest decided ones go first.
const KEEP_PER_COMPANY: i64 = 500;
/// The most rows one read returns.
const MAX_READ: usize = 200;

/// Where a proposal stands. The stored names are a storage contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ProposalStatus {
    /// Waiting for the user.
    Pending,
    /// The user approved it and it was carried out, or handed on.
    Approved,
    Rejected,
    /// No longer wanted: what it proposed changed, or the autopilot stopped.
    Expired,
    /// The user approved it, but carrying it out failed.
    Failed,
}

impl ProposalStatus {
    pub(crate) const ALL: [Self; 5] = [
        Self::Pending,
        Self::Approved,
        Self::Rejected,
        Self::Expired,
        Self::Failed,
    ];

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Rejected => "rejected",
            Self::Expired => "expired",
            Self::Failed => "failed",
        }
    }

    pub(crate) fn parse(stored: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == stored)
    }
}

/// A proposal on its way into the queue.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NewProposal {
    /// Equal for proposals of the same thing, so one is never queued twice.
    pub(crate) key: String,
    pub(crate) proposal: serde_json::Value,
}

/// A proposal as the queue keeps it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct StoredProposal {
    pub(crate) id: i64,
    pub(crate) company: String,
    pub(crate) key: String,
    pub(crate) status: ProposalStatus,
    pub(crate) created_at: DateTime<Utc>,
    pub(crate) decided_at: Option<DateTime<Utc>>,
    pub(crate) proposal: serde_json::Value,
    /// How carrying it out went, or why it expired.
    pub(crate) outcome: Option<String>,
}

/// A company's autopilot state: its mode's stored name and why it paused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ModeRow {
    pub(crate) company: String,
    pub(crate) mode: String,
    pub(crate) paused_reason: Option<String>,
}

impl Store {
    /// Every company's stored autopilot mode.
    pub(crate) fn autopilot_modes(&self) -> Result<Vec<ModeRow>> {
        let mut statement = self.connection.prepare(
            "SELECT company, mode, paused_reason FROM autopilot_state ORDER BY company LIMIT ?1",
        )?;
        let rows = statement.query_map(params![MAX_READ as i64], |row| {
            Ok(ModeRow {
                company: row.get(0)?,
                mode: row.get(1)?,
                paused_reason: row.get(2)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// `company`'s stored mode, `None` when never set.
    pub(crate) fn autopilot_mode(&self, company: &str) -> Result<Option<ModeRow>> {
        Ok(self
            .connection
            .query_row(
                "SELECT company, mode, paused_reason FROM autopilot_state WHERE company = ?1",
                params![company],
                |row| {
                    Ok(ModeRow {
                        company: row.get(0)?,
                        mode: row.get(1)?,
                        paused_reason: row.get(2)?,
                    })
                },
            )
            .optional()?)
    }

    /// Stores `company`'s mode by name; `enabled` mirrors whether it is on.
    pub(crate) fn set_autopilot_mode(
        &mut self,
        company: &str,
        mode: &str,
        enabled: bool,
        paused_reason: Option<&str>,
        at: DateTime<Utc>,
    ) -> Result<()> {
        self.connection.execute(
            "INSERT INTO autopilot_state (company, enabled, paused_reason, updated_at, mode) \
             VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT(company) DO UPDATE SET \
             enabled = excluded.enabled, paused_reason = excluded.paused_reason, \
             updated_at = excluded.updated_at, mode = excluded.mode",
            params![company, enabled, paused_reason, at.timestamp_millis(), mode],
        )?;
        Ok(())
    }

    /// Queues each proposal whose key is not already waiting, up to
    /// [`MAX_PENDING`] waiting in all, and returns how many it queued.
    pub(crate) fn queue_proposals(
        &mut self,
        company: &str,
        proposals: &[NewProposal],
        at: DateTime<Utc>,
    ) -> Result<usize> {
        let mut texts = Vec::with_capacity(proposals.len());
        for proposal in proposals {
            let text = serde_json::to_string(&proposal.proposal).map_err(|source| Error::Json {
                column: "proposal_json",
                source,
            })?;
            if text.len() > MAX_PROPOSAL_BYTES {
                return Err(Error::PayloadTooLarge {
                    size: text.len(),
                    limit: MAX_PROPOSAL_BYTES,
                });
            }
            let key: String = proposal.key.chars().take(MAX_KEY_CHARS).collect();
            texts.push((key, text));
        }
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut waiting: i64 = transaction.query_row(
            "SELECT COUNT(*) FROM autopilot_proposals WHERE company = ?1 AND status = 'pending'",
            params![company],
            |row| row.get(0),
        )?;
        let mut queued = 0;
        for (key, text) in texts {
            if waiting >= MAX_PENDING as i64 {
                break;
            }
            let taken: bool = transaction.query_row(
                "SELECT EXISTS(SELECT 1 FROM autopilot_proposals \
                 WHERE company = ?1 AND dedupe_key = ?2 AND status = 'pending')",
                params![company, key],
                |row| row.get(0),
            )?;
            if taken {
                continue;
            }
            transaction.execute(
                "INSERT INTO autopilot_proposals (company, dedupe_key, status, created_at, \
                 proposal_json) VALUES (?1, ?2, 'pending', ?3, ?4)",
                params![company, key, at.timestamp_millis(), text],
            )?;
            waiting += 1;
            queued += 1;
        }
        // Bounded per company: decided proposals past the newest kept go.
        transaction.execute(
            "DELETE FROM autopilot_proposals WHERE company = ?1 AND status != 'pending' AND id <= \
             (SELECT id FROM autopilot_proposals WHERE company = ?1 \
              ORDER BY id DESC LIMIT 1 OFFSET ?2)",
            params![company, KEEP_PER_COMPANY],
        )?;
        transaction.commit()?;
        Ok(queued)
    }

    /// `company`'s proposals with one of `statuses`, newest first, at most
    /// `limit` (and never more than one read returns).
    pub(crate) fn proposals(
        &self,
        company: &str,
        statuses: &[ProposalStatus],
        limit: usize,
    ) -> Result<Vec<StoredProposal>> {
        let mut statement = self.connection.prepare(
            "SELECT id, company, dedupe_key, status, created_at, decided_at, proposal_json, \
             outcome FROM autopilot_proposals WHERE company = ?1 ORDER BY id DESC",
        )?;
        let rows = statement.query_map(params![company], |row| Ok(proposal_from_row(row)))?;
        let mut found = Vec::new();
        for row in rows {
            let proposal = row??;
            if statuses.contains(&proposal.status) {
                found.push(proposal);
                if found.len() >= limit.min(MAX_READ) {
                    break;
                }
            }
        }
        Ok(found)
    }

    /// The keys of `company`'s proposals decided from `since` on, with
    /// their status, newest first: what the planner leaves alone a while.
    pub(crate) fn decided_since(
        &self,
        company: &str,
        since: DateTime<Utc>,
    ) -> Result<Vec<(String, ProposalStatus)>> {
        let mut statement = self.connection.prepare(
            "SELECT dedupe_key, status FROM autopilot_proposals WHERE company = ?1 \
             AND status != 'pending' AND decided_at >= ?2 ORDER BY id DESC LIMIT ?3",
        )?;
        let rows = statement.query_map(
            params![company, since.timestamp_millis(), KEEP_PER_COMPANY],
            |row| Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?)),
        )?;
        rows.map(|row| {
            let (key, status) = row?;
            Ok((key, status_from(status)?))
        })
        .collect()
    }

    /// Moves `company`'s proposal `id` from pending to `status`. False when
    /// it was no longer pending, so two decisions never both act.
    pub(crate) fn decide_proposal(
        &mut self,
        company: &str,
        id: i64,
        status: ProposalStatus,
        outcome: Option<&str>,
        at: DateTime<Utc>,
    ) -> Result<bool> {
        let changed = self.connection.execute(
            "UPDATE autopilot_proposals SET status = ?3, decided_at = ?4, outcome = ?5 \
             WHERE company = ?1 AND id = ?2 AND status = 'pending'",
            params![
                company,
                id,
                status.as_str(),
                at.timestamp_millis(),
                outcome.map(bounded)
            ],
        )?;
        Ok(changed > 0)
    }

    /// Records how carrying out an approved proposal went.
    pub(crate) fn settle_proposal(
        &mut self,
        company: &str,
        id: i64,
        status: ProposalStatus,
        outcome: &str,
    ) -> Result<()> {
        self.connection.execute(
            "UPDATE autopilot_proposals SET status = ?3, outcome = ?4 \
             WHERE company = ?1 AND id = ?2 AND status IN ('approved', 'failed')",
            params![company, id, status.as_str(), bounded(outcome)],
        )?;
        Ok(())
    }

    /// Expires `company`'s waiting proposals: those with one of `keys`, or
    /// every one without. Returns how many expired.
    pub(crate) fn expire_proposals(
        &mut self,
        company: &str,
        keys: Option<&[String]>,
        outcome: &str,
        at: DateTime<Utc>,
    ) -> Result<usize> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut expired = 0;
        let outcome = bounded(outcome);
        match keys {
            None => {
                expired += transaction.execute(
                    "UPDATE autopilot_proposals SET status = 'expired', decided_at = ?2, \
                     outcome = ?3 WHERE company = ?1 AND status = 'pending'",
                    params![company, at.timestamp_millis(), outcome],
                )?;
            }
            Some(keys) => {
                let mut statement = transaction.prepare_cached(
                    "UPDATE autopilot_proposals SET status = 'expired', decided_at = ?2, \
                     outcome = ?3 WHERE company = ?1 AND status = 'pending' AND dedupe_key = ?4",
                )?;
                for key in keys {
                    expired +=
                        statement.execute(params![company, at.timestamp_millis(), outcome, key])?;
                }
            }
        }
        transaction.commit()?;
        Ok(expired)
    }
}

fn bounded(text: &str) -> String {
    text.chars().take(MAX_OUTCOME_CHARS).collect()
}

fn status_from(stored: String) -> Result<ProposalStatus> {
    ProposalStatus::parse(&stored).ok_or(Error::Unknown {
        column: "status",
        value: stored,
    })
}

fn proposal_from_row(row: &Row<'_>) -> Result<StoredProposal> {
    let text: String = row.get(6)?;
    Ok(StoredProposal {
        id: row.get(0)?,
        company: row.get(1)?,
        key: row.get(2)?,
        status: status_from(row.get(3)?)?,
        created_at: DateTime::from_timestamp_millis(row.get(4)?).unwrap_or_default(),
        decided_at: row
            .get::<_, Option<i64>>(5)?
            .and_then(DateTime::from_timestamp_millis),
        proposal: serde_json::from_str(&text).map_err(|source| Error::Json {
            column: "proposal_json",
            source,
        })?,
        outcome: row.get(7)?,
    })
}
