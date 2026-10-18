//! `routine_fires`: when each company's routines came due. A scheduled fire
//! is keyed by its minute, so a routine never fires twice for one minute,
//! even across app restarts or two app processes.
use super::{Error, Result, Store};
use chrono::{DateTime, Utc};
use rusqlite::{TransactionBehavior, params};

/// Fires kept per routine; older ones go as new ones arrive.
const KEEP_PER_ROUTINE: i64 = 500;
/// The most routines one read returns.
const MAX_ROUTINES: i64 = 256;

/// Why a routine fired. The stored names are a storage contract.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum FireOutcome {
    /// Its schedule came due while the app ran.
    Due,
    /// It came due while the app was closed and caught up once on opening.
    CaughtUp,
    /// The user asked for it now: Run now, or `herdr-vgui routine run`.
    Manual,
}

impl FireOutcome {
    const ALL: [Self; 3] = [Self::Due, Self::CaughtUp, Self::Manual];

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Due => "due",
            Self::CaughtUp => "caught_up",
            Self::Manual => "manual",
        }
    }

    pub(crate) fn parse(stored: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|outcome| outcome.as_str() == stored)
    }
}

/// A routine's newest fire.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LastFire {
    pub(crate) routine: String,
    pub(crate) at: DateTime<Utc>,
    pub(crate) outcome: FireOutcome,
}

impl Store {
    /// Records that `company`'s `routine` fired at `at`, unless a fire at
    /// that very time is already recorded. True when this call recorded it.
    pub(crate) fn claim_routine_fire(
        &mut self,
        company: &str,
        routine: &str,
        at: DateTime<Utc>,
        outcome: FireOutcome,
    ) -> Result<bool> {
        // Immediate, so two processes cannot both see the minute unclaimed.
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let at = at.timestamp_millis();
        let taken: bool = transaction.query_row(
            "SELECT EXISTS(SELECT 1 FROM routine_fires \
             WHERE company = ?1 AND routine = ?2 AND at = ?3)",
            params![company, routine, at],
            |row| row.get(0),
        )?;
        if taken {
            return Ok(false);
        }
        transaction.execute(
            "INSERT INTO routine_fires (company, routine, at, outcome) VALUES (?1, ?2, ?3, ?4)",
            params![company, routine, at, outcome.as_str()],
        )?;
        transaction.execute(
            "DELETE FROM routine_fires WHERE company = ?1 AND routine = ?2 AND id <= \
             (SELECT id FROM routine_fires WHERE company = ?1 AND routine = ?2 \
              ORDER BY id DESC LIMIT 1 OFFSET ?3)",
            params![company, routine, KEEP_PER_ROUTINE],
        )?;
        transaction.commit()?;
        Ok(true)
    }

    /// The newest fire of each of `company`'s routines; with `scheduled`,
    /// counting only the schedule's own fires.
    pub(crate) fn last_routine_fires(
        &self,
        company: &str,
        scheduled: bool,
    ) -> Result<Vec<LastFire>> {
        let mut statement = self.connection.prepare(
            "SELECT routine, at, outcome FROM routine_fires AS fire \
             WHERE company = ?1 AND (?2 = 0 OR outcome != 'manual') AND id = \
             (SELECT id FROM routine_fires WHERE company = ?1 AND routine = fire.routine \
              AND (?2 = 0 OR outcome != 'manual') ORDER BY at DESC, id DESC LIMIT 1) \
             ORDER BY routine LIMIT ?3",
        )?;
        let rows = statement.query_map(params![company, scheduled, MAX_ROUTINES], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, i64>(1)?,
                row.get::<_, String>(2)?,
            ))
        })?;
        rows.map(|row| {
            let (routine, at, outcome) = row?;
            let outcome = FireOutcome::parse(&outcome).ok_or(Error::Unknown {
                column: "outcome",
                value: outcome,
            })?;
            Ok(LastFire {
                routine,
                at: DateTime::from_timestamp_millis(at).unwrap_or_default(),
                outcome,
            })
        })
        .collect()
    }
}
