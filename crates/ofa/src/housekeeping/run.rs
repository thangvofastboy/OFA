//! The one clean up running in the app, whichever window holds it. A run
//! claims [`claim`] before it scans and holds the [`RunClaim`] until it
//! settles, so a manual run, an automatic one and another window never
//! overlap. The phone, `ofa cleanup auto` and the scheduler read
//! [`active`], so which window runs a job does not matter to them.
//!
//! Dropping a claim does no I/O: it asks the run to stop and, for an
//! automatic run that has not settled, queues a `Cancelled` record that the
//! scheduler's loop writes off the UI thread.
use super::{HostSkip, JobKind, JobResult, MAX_RECORD_ITEMS, Outcome, Record, Trigger};
use crate::background_run::{Claim, Slot};
use gpui::WindowId;
use serde::{Deserialize, Serialize};
use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Instant,
};

/// The most records waiting to be written; the oldest goes first.
pub(crate) const MAX_PENDING: usize = 20;

/// A run's id, unique for the life of the app.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub(crate) struct RunId(u64);

impl RunId {
    fn next() -> Self {
        static LAST: AtomicU64 = AtomicU64::new(0);
        Self(LAST.fetch_add(1, Ordering::Relaxed) + 1)
    }
}

/// Where a run is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Phase {
    /// A confirmed removal waits out its countdown.
    Countdown,
    Removing,
    /// A junk process run looks for junk, twice.
    Sampling,
    Scanning,
    /// A junk process run stops what both looks found.
    Stopping,
    /// Workspace worktrees go through Herdr.
    Worktrees,
}

/// What a run tells about itself when it claims.
pub(crate) struct Start {
    /// The SSH device it runs on; None for this machine.
    pub(crate) host: Option<String>,
    pub(crate) kind: JobKind,
    pub(crate) phase: Phase,
    /// None for a run a person started.
    pub(crate) trigger: Option<Trigger>,
    pub(crate) window: WindowId,
    pub(crate) window_title: String,
}

/// The run in progress, as others read it.
#[derive(Clone, Debug)]
pub(crate) struct ActiveRun {
    cancel: Arc<AtomicBool>,
    /// When its countdown ends, while one runs.
    pub(crate) countdown_until: Option<Instant>,
    /// The SSH device it runs on; None for this machine.
    pub(crate) host: Option<String>,
    pub(crate) id: RunId,
    pub(crate) kind: JobKind,
    pub(crate) phase: Phase,
    pub(crate) trigger: Option<Trigger>,
    pub(crate) window: WindowId,
    pub(crate) window_title: String,
}

#[cfg(not(test))]
static CLEANUP_RUN: Slot = Slot::new();
#[cfg(not(test))]
static ACTIVE: Mutex<Option<ActiveRun>> = Mutex::new(None);
#[cfg(not(test))]
static PENDING: Mutex<Vec<Record>> = Mutex::new(Vec::new());
/// How the last [`MAX_PENDING`] recorded runs ended, by id, kept after their
/// records are written, so a later record cannot hide how a run ended.
#[cfg(not(test))]
static ENDED: Mutex<Vec<(RunId, Outcome)>> = Mutex::new(Vec::new());

// Under test each test thread has its own, as `phone::SCAN_IDS` does, so
// tests running side by side never refuse each other's runs.
#[cfg(test)]
thread_local! {
    static CLEANUP_RUN: &'static Slot = Box::leak(Box::new(Slot::new()));
    static ACTIVE: Mutex<Option<ActiveRun>> = const { Mutex::new(None) };
    static PENDING: Mutex<Vec<Record>> = const { Mutex::new(Vec::new()) };
    static ENDED: Mutex<Vec<(RunId, Outcome)>> = const { Mutex::new(Vec::new()) };
}

fn slot() -> &'static Slot {
    #[cfg(not(test))]
    {
        &CLEANUP_RUN
    }
    #[cfg(test)]
    {
        CLEANUP_RUN.with(|slot| *slot)
    }
}

/// `f` over the shared run; under test, nothing once the thread is ending.
fn with_active<T: Default>(f: impl FnOnce(&mut Option<ActiveRun>) -> T) -> T {
    let run = |active: &Mutex<Option<ActiveRun>>| {
        f(&mut active.lock().unwrap_or_else(PoisonError::into_inner))
    };
    #[cfg(not(test))]
    {
        run(&ACTIVE)
    }
    #[cfg(test)]
    {
        ACTIVE.try_with(run).unwrap_or_default()
    }
}

fn with_ended<T: Default>(f: impl FnOnce(&mut Vec<(RunId, Outcome)>) -> T) -> T {
    let run = |ended: &Mutex<Vec<(RunId, Outcome)>>| {
        f(&mut ended.lock().unwrap_or_else(PoisonError::into_inner))
    };
    #[cfg(not(test))]
    {
        run(&ENDED)
    }
    #[cfg(test)]
    {
        ENDED.try_with(run).unwrap_or_default()
    }
}

/// How the run `id` ended, while it is among the last ones recorded.
pub(crate) fn ended_as(id: RunId) -> Option<Outcome> {
    with_ended(|ended| {
        ended
            .iter()
            .rev()
            .find(|(run, _)| *run == id)
            .map(|(_, outcome)| *outcome)
    })
}

fn with_pending<T: Default>(f: impl FnOnce(&mut Vec<Record>) -> T) -> T {
    let run = |pending: &Mutex<Vec<Record>>| {
        f(&mut pending.lock().unwrap_or_else(PoisonError::into_inner))
    };
    #[cfg(not(test))]
    {
        run(&PENDING)
    }
    #[cfg(test)]
    {
        PENDING.try_with(run).unwrap_or_default()
    }
}

/// Claims the app's one clean up run; None while another holds it, which
/// [`active`] names.
pub(crate) fn claim(start: Start) -> Option<RunClaim> {
    let held = slot().claim()?;
    let cancel = Arc::new(AtomicBool::new(false));
    let id = RunId::next();
    with_active(|active| {
        *active = Some(ActiveRun {
            cancel: cancel.clone(),
            countdown_until: None,
            host: start.host.clone(),
            id,
            kind: start.kind,
            phase: start.phase,
            trigger: start.trigger.clone(),
            window: start.window,
            window_title: start.window_title,
        });
    });
    Some(RunClaim {
        cancel,
        host: start.host,
        id,
        kind: start.kind,
        settled: false,
        trigger: start.trigger,
        _held: held,
    })
}

/// The run in progress, if any.
pub(crate) fn active() -> Option<ActiveRun> {
    with_active(|active| active.clone())
}

/// The records waiting to be written, oldest first, taken.
pub(crate) fn take_pending() -> Vec<Record> {
    with_pending(std::mem::take)
}

/// Whether any record waits to be written.
pub(crate) fn has_pending() -> bool {
    with_pending(|pending| !pending.is_empty())
}

/// Puts back `records` a write failed for, before any queued since, within
/// [`MAX_PENDING`]: the oldest go first when there are too many.
pub(crate) fn requeue(records: Vec<Record>) {
    with_pending(|pending| {
        let newer = std::mem::replace(pending, records);
        pending.extend(newer);
        let over = pending.len().saturating_sub(MAX_PENDING);
        for dropped in pending.drain(..over) {
            tracing::warn!(run = ?dropped.id, "Housekeeping record dropped: too many waiting");
        }
    });
}

/// Asks the automatic run `id` to stop, whatever window holds it: the
/// window then stops it in the phase it is in. False when `id` is not the
/// run in progress, or that run is a person's.
pub(crate) fn cancel(id: RunId) -> bool {
    with_active(|active| match active.as_ref() {
        Some(run) if run.id == id && run.trigger.is_some() => {
            run.cancel.store(true, Ordering::Release);
            true
        }
        _ => false,
    })
}

fn queue(record: Record) {
    with_ended(|ended| {
        if ended.len() >= MAX_PENDING {
            ended.remove(0);
        }
        ended.push((record.id, record.outcome));
    });
    with_pending(|pending| {
        if pending.len() >= MAX_PENDING {
            let dropped = pending.remove(0);
            tracing::warn!(run = ?dropped.id, "Housekeeping record dropped: too many waiting");
        }
        pending.push(record);
    });
}

/// The claim of the run in progress; see the module's notes.
pub(crate) struct RunClaim {
    cancel: Arc<AtomicBool>,
    host: Option<String>,
    id: RunId,
    kind: JobKind,
    /// Its record is queued already.
    settled: bool,
    trigger: Option<Trigger>,
    _held: Claim,
}

impl RunClaim {
    pub(crate) fn id(&self) -> RunId {
        self.id
    }

    /// What started it; None for a person.
    pub(crate) fn trigger(&self) -> Option<&Trigger> {
        self.trigger.as_ref()
    }

    /// Whether [`cancel`] asked it to stop.
    pub(crate) fn cancel_requested(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }

    pub(crate) fn set_phase(&self, phase: Phase) {
        self.update(|run| {
            run.phase = phase;
            run.countdown_until = None;
        });
    }

    /// Enters its countdown, which ends at `until`.
    pub(crate) fn count_down(&self, until: Instant) {
        self.update(|run| {
            run.phase = Phase::Countdown;
            run.countdown_until = Some(until);
        });
    }

    fn update(&self, change: impl FnOnce(&mut ActiveRun)) {
        with_active(|active| {
            if let Some(run) = active.as_mut().filter(|run| run.id == self.id) {
                change(run);
            }
        });
    }

    /// Queues the record of an automatic run, which then pushes nothing when
    /// dropped. A run a person started is never recorded.
    pub(crate) fn settle(&mut self, outcome: Outcome, result: JobResult, items: Vec<String>) {
        if self.settled {
            return;
        }
        self.settled = true;
        if let Some(record) = self.record(outcome, result, items) {
            tracing::info!(run = ?record.id, outcome = ?record.outcome, result = ?record.result, "Automatic clean up settled");
            queue(record);
        }
    }

    /// Lets the claim go to the same run's next claim, which records the
    /// run: queues nothing.
    pub(crate) fn pass_on(mut self) {
        self.settled = true;
    }

    /// Ends a run that found nothing to do: no record, now or when dropped,
    /// so a junk check every 15 minutes does not flood the history.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the junk run (J4.T9) discards an empty run")
    )]
    pub(crate) fn discard(mut self) {
        self.settled = true;
    }

    fn record(
        &self,
        outcome: Outcome,
        result: JobResult,
        mut items: Vec<String>,
    ) -> Option<Record> {
        let trigger = self.trigger.clone()?;
        let more = items.len().saturating_sub(MAX_RECORD_ITEMS);
        items.truncate(MAX_RECORD_ITEMS);
        Some(Record {
            at: chrono::Utc::now(),
            host: self.host.clone(),
            id: self.id,
            items,
            kind: self.kind,
            more,
            outcome,
            result,
            skipped: None,
            trigger,
        })
    }

    /// Settles an automatic run that passed over its SSH device for
    /// `reason`, removing nothing.
    pub(crate) fn skip(&mut self, reason: HostSkip) {
        if self.settled {
            return;
        }
        self.settled = true;
        if let Some(mut record) =
            self.record(Outcome::Done, JobResult::nothing(self.kind), Vec::new())
        {
            record.skipped = Some(reason);
            tracing::info!(run = ?record.id, host = ?record.host, ?reason, "Automatic clean up skipped an SSH device");
            queue(record);
        }
    }
}

/// Queues the record of an automatic run `trigger` started that passed
/// over the SSH device `host` for `reason` without claiming: no window
/// could run it.
pub(crate) fn record_skip(host: &str, trigger: Trigger, reason: HostSkip) {
    tracing::info!(host, ?reason, "Automatic clean up skipped an SSH device");
    queue(Record {
        at: chrono::Utc::now(),
        host: Some(host.to_owned()),
        id: RunId::next(),
        items: Vec::new(),
        kind: JobKind::Files,
        more: 0,
        outcome: Outcome::Done,
        result: JobResult::nothing(JobKind::Files),
        skipped: Some(reason),
        trigger,
    });
}

impl Drop for RunClaim {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Release);
        if !self.settled
            && let Some(record) = self.record(
                Outcome::Cancelled,
                JobResult::nothing(self.kind),
                Vec::new(),
            )
        {
            queue(record);
        }
        with_active(|active| {
            if active.as_ref().is_some_and(|run| run.id == self.id) {
                *active = None;
            }
        });
        // `_held` frees the slot after this, so `active` is clear by then.
    }
}

#[cfg(test)]
impl ActiveRun {
    /// The run was asked to stop.
    pub(crate) fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }
}
