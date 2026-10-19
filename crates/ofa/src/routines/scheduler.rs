//! The app's routine timer. It sleeps until the active company's next
//! routine is due (at most a minute, so edits and a company switch are
//! seen), records each fire in the ledger's `routine_fires` off the UI
//! thread, and keeps a notice for every fire it recorded. A minute another
//! process or an earlier run already recorded is not offered again.
use super::plan::{self, Slot};
use crate::{
    company::{CatchUp, Company, RoutineAction},
    digest::Digest,
    ledger::{FireOutcome, LastFire, Store},
};
use chrono::{DateTime, Local, Utc};
use gpui::{App, AsyncApp, Global};
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

/// The longest the timer sleeps between looks at the companies.
const MAX_SLEEP: Duration = Duration::from_secs(60);
/// Past the due minute, so the minute has surely begun when it wakes.
const MARGIN: Duration = Duration::from_millis(500);
/// Notices kept at once; the oldest goes first.
const MAX_PENDING: usize = 8;

/// A routine that came due and waits for the user.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Due {
    pub(crate) company: String,
    pub(crate) routine: String,
    pub(crate) at: DateTime<Utc>,
    pub(crate) catch_up: bool,
    /// The digest a `digest` routine shows, in place of a dispatch dialog.
    pub(crate) report: Option<String>,
}

/// The routines waiting for the user, oldest first. Installed only by the
/// normal app with a ledger, since only the ledger keeps a minute from
/// firing twice.
#[derive(Default)]
pub(crate) struct Scheduler {
    pending: Vec<Due>,
    /// The newest digest a routine made, which the phone shows too.
    latest_digest: Option<String>,
}

impl Global for Scheduler {}

impl Scheduler {
    /// Adds `due`, replacing an older notice of the same routine.
    pub(crate) fn offer(&mut self, due: Due) {
        if let Some(report) = &due.report {
            self.latest_digest = Some(report.clone());
        }
        self.pending
            .retain(|old| old.company != due.company || old.routine != due.routine);
        if self.pending.len() >= MAX_PENDING {
            self.pending.remove(0);
        }
        self.pending.push(due);
    }

    /// The newest digest a routine made, as text.
    pub(crate) fn latest_digest(cx: &App) -> Option<&str> {
        cx.try_global::<Self>()?.latest_digest.as_deref()
    }

    pub(crate) fn pending(cx: &App) -> &[Due] {
        cx.try_global::<Self>()
            .map_or(&[], |scheduler| scheduler.pending.as_slice())
    }

    /// Forgets the notice of `company`'s `routine`.
    pub(crate) fn dismiss(company: &str, routine: &str, cx: &mut App) {
        if cx.has_global::<Self>() {
            cx.global_mut::<Self>()
                .pending
                .retain(|due| due.company != company || due.routine != routine);
        }
    }
}

/// Starts the timer. Only the normal app calls it, after the ledger.
pub(crate) fn install(cx: &mut App) {
    let Some(path) = crate::ledger::global().map(|ledger| ledger.path().to_owned()) else {
        tracing::info!("No ledger; routines will not come due");
        return;
    };
    cx.set_global(Scheduler::default());
    cx.spawn(async move |cx| run(path, cx).await).detach();
}

async fn run(path: PathBuf, cx: &mut AsyncApp) {
    let mut checked = Utc::now();
    let mut caught_up = HashSet::new();
    loop {
        let company = cx.update(|cx| crate::company::active(cx));
        let wants_catch_up = company
            .routines
            .iter()
            .any(|routine| routine.enabled && routine.catch_up == CatchUp::Once);
        if caught_up.insert(company.slug.clone()) && wants_catch_up {
            let (read, slug) = (path.clone(), company.slug.clone());
            let last = cx
                .background_executor()
                .spawn(async move { last_scheduled(&read, &slug) })
                .await;
            match last {
                Ok(last) => {
                    let slots = plan::catch_up(&company.routines, &last, &Local::now());
                    offer(&path, &company, slots, cx).await;
                }
                Err(error) => tracing::warn!(%error, "Cannot read when routines last ran"),
            }
        }
        let now = Utc::now();
        let slots = plan::due(
            &company.routines,
            &checked.with_timezone(&Local),
            &now.with_timezone(&Local),
        );
        checked = now;
        offer(&path, &company, slots, cx).await;
        let sleep = plan::next_due(&company.routines, &Local::now())
            .and_then(|at| (at - Utc::now()).to_std().ok())
            .map_or(MAX_SLEEP, |wait| (wait + MARGIN).min(MAX_SLEEP))
            .max(Duration::from_secs(1));
        cx.background_executor().timer(sleep).await;
    }
}

/// Records each slot's fire and offers the ones this call recorded.
async fn offer(path: &Path, company: &Arc<Company>, slots: Vec<Slot>, cx: &mut AsyncApp) {
    for slot in slots {
        let outcome = if slot.catch_up {
            FireOutcome::CaughtUp
        } else {
            FireOutcome::Due
        };
        let (claim_path, slug, routine) =
            (path.to_owned(), company.slug.clone(), slot.routine.clone());
        let claimed = cx
            .background_executor()
            .spawn(async move {
                Store::open(&claim_path)?.claim_routine_fire(&slug, &routine, slot.at, outcome)
            })
            .await;
        let digest = company
            .routine(&slot.routine)
            .is_some_and(|routine| routine.action == RoutineAction::Digest);
        match claimed {
            Ok(true) => {
                let report = if digest {
                    read_digest(path, company, slot.at, cx).await
                } else {
                    None
                };
                if digest && report.is_none() {
                    continue;
                }
                cx.update(|cx| {
                    cx.default_global::<Scheduler>().offer(Due {
                        company: company.slug.clone(),
                        routine: slot.routine,
                        at: slot.at,
                        catch_up: slot.catch_up,
                        report,
                    });
                    cx.refresh_windows();
                });
            }
            Ok(false) => tracing::debug!(routine = slot.routine, "Routine already fired"),
            Err(error) => tracing::warn!(%error, "Cannot record a routine fire"),
        }
    }
}

/// The company's digest of the day `at` falls on, read off the UI thread;
/// `None` when the ledger cannot be read.
async fn read_digest(
    path: &Path,
    company: &Arc<Company>,
    at: DateTime<Utc>,
    cx: &mut AsyncApp,
) -> Option<String> {
    let (read, slug, name) = (
        path.to_owned(),
        company.slug.clone(),
        company.display_name().to_owned(),
    );
    let day = at.with_timezone(&Local).date_naive();
    let digest = cx
        .background_executor()
        .spawn(async move { Digest::read(&read, &slug, &name, day) })
        .await;
    match digest {
        Ok(digest) => Some(digest.text()),
        Err(error) => {
            tracing::warn!(%error, "Cannot read the digest");
            None
        }
    }
}

/// When each routine's schedule last fired; blocks.
fn last_scheduled(
    path: &Path,
    company: &str,
) -> crate::ledger::Result<HashMap<String, DateTime<Utc>>> {
    let Some(store) = Store::open_read(path)? else {
        return Ok(HashMap::new());
    };
    Ok(store
        .last_routine_fires(company, true)?
        .into_iter()
        .map(|LastFire { routine, at, .. }| (routine, at))
        .collect())
}

/// Records a fire the user asked for, off the UI thread, when the app keeps
/// a ledger.
pub(crate) fn record_manual(company: &str, routine: &str, cx: &App) {
    let Some(path) = crate::ledger::global().map(|ledger| ledger.path().to_owned()) else {
        return;
    };
    let (company, routine) = (company.to_owned(), routine.to_owned());
    cx.background_executor()
        .spawn(async move {
            let recorded = Store::open(&path).and_then(|mut store| {
                store.claim_routine_fire(&company, &routine, Utc::now(), FireOutcome::Manual)
            });
            if let Err(error) = recorded {
                tracing::warn!(%error, "Cannot record a routine run");
            }
        })
        .detach();
}
