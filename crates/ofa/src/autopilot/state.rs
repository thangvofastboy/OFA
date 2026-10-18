//! The app's autopilot as a GPUI global: each company's mode, the active
//! company's approval queue as last read from the ledger, the autopilot's
//! own orchestrator workers, and the outcomes the queue panel shows. Every
//! ledger read and write runs on the background executor.
use super::{AutopilotMode, Error, Proposal, merge, sync::Workers};
use crate::{
    company::{self, Company},
    ledger::{self, NewEntry, ProposalStatus, Store, StoredProposal, Subject, TimelineKind},
};
use chrono::{DateTime, Utc};
use gpui::{App, BorrowAppContext, Global, Task};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::PathBuf,
};
use uuid::Uuid;

/// Outcomes kept for the panel; the oldest goes first.
const MAX_NOTICES: usize = 16;
/// Decided proposals the panel lists under the waiting ones.
pub(crate) const RECENT: usize = 30;

/// A proposal as the queue panel shows it: as stored, and parsed once.
#[derive(Clone, Debug)]
pub(crate) struct Row {
    pub(crate) stored: StoredProposal,
    /// `None` when its JSON is not a proposal this build reads.
    pub(crate) proposal: Option<Proposal>,
}

impl From<StoredProposal> for Row {
    fn from(stored: StoredProposal) -> Self {
        let proposal = serde_json::from_value(stored.proposal.clone()).ok();
        Self { stored, proposal }
    }
}

/// The active company's queue: waiting proposals, then recent decisions.
#[derive(Clone, Debug, Default)]
pub(crate) struct Queue {
    pub(crate) company: String,
    pub(crate) rows: Vec<Row>,
}

impl Queue {
    pub(crate) fn waiting(&self) -> impl Iterator<Item = &Row> {
        self.rows
            .iter()
            .filter(|row| row.stored.status == ProposalStatus::Pending)
    }
}

/// How an approved proposal, or an action it handed on, went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Notice {
    pub(crate) at: DateTime<Utc>,
    pub(crate) text: String,
    pub(crate) failed: bool,
}

/// What an emergency stop did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Stopped {
    /// The companies whose autopilot it turned off.
    pub(crate) companies: Vec<String>,
    /// The waiting proposals it cleared from the panel.
    pub(crate) cleared: usize,
}

#[derive(Debug)]
pub(crate) struct Autopilot {
    pub(super) ledger: PathBuf,
    modes: HashMap<String, AutopilotMode>,
    pub(super) workers: Workers,
    pub(super) queue: Queue,
    notices: VecDeque<Notice>,
    /// Companies whose proposing of new work is paused for their budget.
    pub(super) paused: HashSet<String>,
    /// Each company's last planning summary, recorded when it changes.
    pub(super) summaries: HashMap<String, String>,
    pub(super) merges: Vec<merge::Job>,
    /// Plan at the next tick rather than waiting for the period.
    pub(super) wake: bool,
    /// Proposals being decided, so a double click acts once.
    pub(super) deciding: HashSet<i64>,
}

impl Global for Autopilot {}

impl Autopilot {
    pub(crate) fn new(ledger: PathBuf) -> Self {
        Self {
            ledger,
            modes: HashMap::new(),
            workers: Workers::default(),
            queue: Queue::default(),
            notices: VecDeque::new(),
            paused: HashSet::new(),
            summaries: HashMap::new(),
            merges: Vec::new(),
            wake: true,
            deciding: HashSet::new(),
        }
    }

    /// `company`'s mode; the implicit company's is always off.
    pub(crate) fn mode_of(&self, company: &Company) -> AutopilotMode {
        if company.implicit {
            return AutopilotMode::Off;
        }
        self.modes.get(&company.slug).copied().unwrap_or_default()
    }

    pub(super) fn load_modes(&mut self, modes: impl IntoIterator<Item = (String, AutopilotMode)>) {
        for (slug, mode) in modes {
            self.modes.entry(slug).or_insert(mode);
        }
        self.wake = true;
    }

    pub(super) fn set_mode_of(&mut self, slug: &str, mode: AutopilotMode) {
        self.modes.insert(slug.to_owned(), mode);
        if !mode.proposes() {
            self.paused.remove(slug);
            if self.queue.company == slug {
                self.queue
                    .rows
                    .retain(|row| row.stored.status != ProposalStatus::Pending);
            }
        }
        self.wake = true;
    }

    /// Turns every proposing company's autopilot off at once, stops the
    /// workers, and clears the waiting proposals shown. Merges already sent
    /// to GitHub finish there; nothing else runs on.
    pub(crate) fn stop(&mut self) -> Stopped {
        let mut companies: Vec<String> = self
            .modes
            .iter()
            .filter(|(_, mode)| mode.proposes())
            .map(|(slug, _)| slug.clone())
            .collect();
        companies.sort();
        for slug in &companies {
            self.modes.insert(slug.clone(), AutopilotMode::Off);
        }
        let before = self.queue.rows.len();
        self.queue
            .rows
            .retain(|row| row.stored.status != ProposalStatus::Pending);
        self.workers.clear();
        self.paused.clear();
        Stopped {
            companies,
            cleared: before - self.queue.rows.len(),
        }
    }

    /// Notes whether company `slug` is over its hard budget, and the
    /// timeline entry a change calls for: a pause of new work, or its end.
    pub(super) fn budget(
        &mut self,
        slug: &str,
        over: bool,
    ) -> Option<(TimelineKind, &'static str)> {
        if over && self.paused.insert(slug.to_owned()) {
            return Some((
                TimelineKind::BudgetPause,
                "At or past the hard budget: no new dispatches are proposed",
            ));
        }
        if !over && self.paused.remove(slug) {
            return Some((
                TimelineKind::AutopilotPlan,
                "Within the hard budget again: dispatches are proposed",
            ));
        }
        None
    }

    pub(super) fn notice(&mut self, text: String, failed: bool) {
        if self.notices.len() >= MAX_NOTICES {
            self.notices.pop_front();
        }
        self.notices.push_back(Notice {
            at: Utc::now(),
            text,
            failed,
        });
    }

    pub(crate) fn notices(&self) -> impl DoubleEndedIterator<Item = &Notice> {
        self.notices.iter()
    }

    pub(crate) fn queue(&self) -> &Queue {
        &self.queue
    }

    pub(crate) fn summary(&self, slug: &str) -> Option<&str> {
        self.summaries.get(slug).map(String::as_str)
    }

    pub(crate) fn synced(&self) -> usize {
        self.workers.len()
    }
}

/// The active company's autopilot mode; off without an autopilot.
pub(crate) fn mode(company: &Company, cx: &App) -> AutopilotMode {
    cx.try_global::<Autopilot>()
        .map_or(AutopilotMode::Off, |autopilot| autopilot.mode_of(company))
}

/// How many proposals of the active company wait for the user.
pub(crate) fn waiting(cx: &App) -> usize {
    let slug = company::active(cx).slug.clone();
    cx.try_global::<Autopilot>()
        .filter(|autopilot| autopilot.queue.company == slug)
        .map_or(0, |autopilot| autopilot.queue.waiting().count())
}

/// The timeline the autopilot records a company's planning in: its own,
/// keyed apart from every repository's runs.
pub(crate) fn subject(slug: &str) -> Subject {
    let key = format!("ofa:company:{slug}");
    Subject::Run {
        repo: Uuid::new_v5(&Uuid::NAMESPACE_URL, key.as_bytes()),
        run: format!("autopilot:{slug}"),
    }
}

/// Records `kind` with `reason` in company `slug`'s autopilot timeline.
pub(super) fn record(slug: &str, kind: TimelineKind, reason: &str) {
    if let Some(ledger) = ledger::global() {
        let payload = serde_json::json!({ "reason": ledger::excerpt(reason) });
        ledger.record(
            subject(slug),
            NewEntry::now(kind, ledger::actor::USER, payload),
        );
    }
}

/// Runs `work` on a store of the ledger at `path`, on the background
/// executor.
pub(super) fn with_store<T: Send + 'static>(
    path: PathBuf,
    cx: &App,
    work: impl FnOnce(&mut Store) -> ledger::Result<T> + Send + 'static,
) -> Task<ledger::Result<T>> {
    cx.background_executor()
        .spawn(async move { work(&mut Store::open(&path)?) })
}

/// Sets company `slug`'s mode. Turning it off stops its workers and
/// expires its waiting proposals; turning it on starts planning at once.
pub(crate) fn set_mode(slug: &str, mode: AutopilotMode, cx: &mut App) -> Result<(), Error> {
    if slug == company::DEFAULT_SLUG {
        return Err(Error::ImplicitCompany);
    }
    let Some(path) = cx
        .try_global::<Autopilot>()
        .map(|autopilot| autopilot.ledger.clone())
    else {
        return Err(Error::NoLedger);
    };
    let previous = cx
        .try_global::<Autopilot>()
        .and_then(|autopilot| autopilot.modes.get(slug).copied())
        .unwrap_or_default();
    cx.update_global::<Autopilot, _>(|autopilot, _| {
        autopilot.set_mode_of(slug, mode);
        if !mode.proposes() {
            autopilot.workers.clear();
        }
    });
    if previous != mode {
        let (kind, reason) = match mode {
            AutopilotMode::Off => (TimelineKind::AutopilotOff, "Turned off"),
            AutopilotMode::Supervised => (
                TimelineKind::AutopilotOn,
                "Supervised: proposals wait for approval",
            ),
            AutopilotMode::Auto => (
                TimelineKind::AutopilotOn,
                "Auto: proposals at the auto level run without approval",
            ),
        };
        record(slug, kind, reason);
    }
    persist(path, vec![slug.to_owned()], mode, None, cx);
    cx.refresh_windows();
    Ok(())
}

/// Turns every company's autopilot off now and clears their waiting
/// proposals, in memory at once and in the ledger off the UI thread.
pub(crate) fn emergency_stop(cx: &mut App) -> Result<Stopped, Error> {
    let Some(path) = cx
        .try_global::<Autopilot>()
        .map(|autopilot| autopilot.ledger.clone())
    else {
        return Err(Error::NoLedger);
    };
    let stopped = cx.update_global::<Autopilot, _>(|autopilot, _| autopilot.stop());
    // The active company is stopped and cleared even when it never ran here.
    let active = company::active(cx);
    let mut companies = stopped.companies.clone();
    if !active.implicit && !companies.contains(&active.slug) {
        companies.push(active.slug.clone());
    }
    for slug in &stopped.companies {
        record(slug, TimelineKind::AutopilotOff, "Emergency stop");
    }
    persist(
        path,
        companies,
        AutopilotMode::Off,
        Some("Emergency stop"),
        cx,
    );
    cx.refresh_windows();
    Ok(stopped)
}

/// Stores `mode` for `companies` and, when it is off, expires their
/// waiting proposals with `reason`.
fn persist(
    path: PathBuf,
    companies: Vec<String>,
    mode: AutopilotMode,
    reason: Option<&'static str>,
    cx: &mut App,
) {
    let task = with_store(path, cx, move |store| {
        stop_in(store, &companies, mode, reason, Utc::now())
    });
    cx.spawn(async move |cx| {
        if let Err(error) = task.await {
            tracing::warn!(%error, "Cannot store the autopilot mode");
        }
        cx.update(super::runner::refresh_queue);
    })
    .detach();
}

/// Stores `mode` for each of `companies`, expiring their waiting proposals
/// when it is off. Returns how many expired. Blocks.
pub(crate) fn stop_in(
    store: &mut Store,
    companies: &[String],
    mode: AutopilotMode,
    reason: Option<&str>,
    at: DateTime<Utc>,
) -> ledger::Result<usize> {
    let mut expired = 0;
    for slug in companies {
        store.set_autopilot_mode(slug, mode.key(), mode.proposes(), reason, at)?;
        if !mode.proposes() {
            let why = reason.unwrap_or("The autopilot was turned off");
            expired += store.expire_proposals(slug, None, why, at)?;
        }
    }
    Ok(expired)
}
