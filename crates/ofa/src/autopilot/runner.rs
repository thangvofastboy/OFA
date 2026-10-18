//! The autopilot's timer. Every tick it takes its workers' snapshots and
//! moves merges on; every [`PLAN_EVERY`] (or at once after a change) it
//! gathers what the planner needs from prepared state on the UI thread,
//! reads review and gate progress from the ledger on the background
//! executor, plans, queues new proposals, expires stale ones, and records
//! changes of plan and budget pauses in the company's autopilot timeline.
use super::{
    Autopilot, AutopilotMode,
    decide::notice,
    plan::{self, AutopilotInput, DueRoutine, GateProgress, RepoFacts, RunFacts},
    state::{RECENT, Row, record, with_store},
    sync::{self, window_facts},
};
use crate::{
    company::{self, BudgetState, Company, RepoRef},
    gates::{self, GateKind, GateState},
    ledger::{
        self, MAX_PENDING, MAX_ROWS, NewProposal, ProposalStatus, Query, ReviewState, Store,
        StoredProposal, TimelineKind,
    },
    orchestrator::{Owner, RunState, Snapshot},
};
use chrono::{Duration as Span, Utc};
use gpui::{App, AsyncApp, BorrowAppContext};
use herdr_client::protocol::AgentStatus;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

/// How often workers and merges are looked at.
const TICK: Duration = Duration::from_secs(2);
/// How often the autopilot plans.
pub(crate) const PLAN_EVERY: Duration = Duration::from_secs(30);
/// The most runs of one repository the planner reads the ledger for.
const MAX_RUNS: usize = 64;

/// Starts the autopilot. Only the normal app calls it, after the ledger.
pub(crate) fn install(cx: &mut App) {
    let Some(path) = ledger::global().map(|ledger| ledger.path().to_owned()) else {
        tracing::info!("No ledger; the autopilot is off");
        return;
    };
    cx.set_global(Autopilot::new(path.clone()));
    let modes = with_store(path, cx, |store| store.autopilot_modes());
    cx.spawn(async move |cx| {
        match modes.await {
            Ok(rows) => cx.update(|cx| {
                cx.update_global::<Autopilot, _>(|autopilot, _| {
                    autopilot.load_modes(
                        rows.into_iter()
                            .map(|row| (row.company, AutopilotMode::parse(&row.mode))),
                    );
                });
            }),
            Err(error) => tracing::warn!(%error, "Cannot read the autopilot modes"),
        }
        run(cx).await;
    })
    .detach();
}

async fn run(cx: &mut AsyncApp) {
    let mut planned: Option<Instant> = None;
    loop {
        if let Some(job) = cx.update(|cx| tick(&mut planned, cx)) {
            let gathered = cx
                .background_executor()
                .spawn(async move { job.run() })
                .await;
            cx.update(|cx| apply(gathered, cx));
        }
        cx.background_executor().timer(TICK).await;
    }
}

/// One tick on the UI thread; a planning job when one is due.
fn tick(planned: &mut Option<Instant>, cx: &mut App) -> Option<Job> {
    let notices = cx.update_global::<Autopilot, _>(|autopilot, _| autopilot.workers.poll());
    let active = company::active(cx);
    for outcome in notices {
        match outcome.outcome {
            Ok(text) => notice(crate::i18n::tr(text).to_owned(), false, cx),
            Err(error) => {
                let text = company::describe(error.as_ref());
                record(&active.slug, TimelineKind::AutopilotDecision, &text);
                notice(text, true, cx);
            }
        }
    }
    super::merge::poll(cx);
    let mode = super::mode(&active, cx);
    let (stale_queue, wake) = cx.update_global::<Autopilot, _>(|autopilot, _| {
        (
            autopilot.queue.company != active.slug,
            std::mem::take(&mut autopilot.wake),
        )
    });
    if !mode.proposes() {
        cx.update_global::<Autopilot, _>(|autopilot, _| autopilot.workers.clear());
        if stale_queue {
            refresh_queue(cx);
        }
        return None;
    }
    let due = wake || stale_queue || planned.is_none_or(|at| at.elapsed() >= PLAN_EVERY);
    if !due {
        return None;
    }
    *planned = Some(Instant::now());
    let home = crate::config::home().ok();
    let facts = window_facts(cx);
    let wanted = sync::wanted(&active, home.as_deref());
    let (path, snapshots) = cx.update_global::<Autopilot, _>(|autopilot, _| {
        autopilot.workers.reconcile(&wanted, facts.tokens.as_ref());
        let snapshots: Vec<(String, Snapshot)> = autopilot
            .workers
            .snapshots()
            .map(|(path, snapshot)| (path.to_owned(), snapshot.clone()))
            .collect();
        (autopilot.ledger.clone(), snapshots)
    });
    let routines_due = crate::routines::Scheduler::pending(cx)
        .iter()
        .filter(|due| due.company == active.slug)
        .map(|due| DueRoutine {
            name: due.routine.clone(),
            at: due.at,
        })
        .collect();
    let over_budget = company::budget_state(&active.budgets, company::spend(&active, cx))
        == BudgetState::OverHard;
    Some(Job {
        agents: facts.agents,
        capped: company::capped_members(&active, cx),
        company: active,
        home,
        over_budget,
        path,
        routines_due,
        snapshots,
    })
}

/// What one plan needs, gathered on the UI thread from prepared state.
struct Job {
    agents: HashMap<String, AgentStatus>,
    capped: HashSet<String>,
    company: Arc<Company>,
    home: Option<PathBuf>,
    over_budget: bool,
    path: PathBuf,
    routines_due: Vec<DueRoutine>,
    snapshots: Vec<(String, Snapshot)>,
}

/// What planning found, for the UI thread.
struct Gathered {
    slug: String,
    over_budget: bool,
    rows: Option<Vec<StoredProposal>>,
    summary: Option<String>,
}

impl Job {
    /// Reads the ledger, plans, and updates the queue. Blocks.
    fn run(self) -> Gathered {
        let slug = self.company.slug.clone();
        let over_budget = self.over_budget;
        match self.plan() {
            Ok((rows, summary)) => Gathered {
                slug,
                over_budget,
                rows: Some(rows),
                summary: Some(summary),
            },
            Err(error) => {
                tracing::warn!(%error, "Autopilot planning failed");
                Gathered {
                    slug,
                    over_budget,
                    rows: None,
                    summary: None,
                }
            }
        }
    }

    fn plan(&self) -> ledger::Result<(Vec<StoredProposal>, String)> {
        let mut store = Store::open(&self.path)?;
        let company = &*self.company;
        let repos: Vec<RepoFacts> = self
            .snapshots
            .iter()
            .filter_map(|(path, snapshot)| {
                repo_facts(
                    company,
                    path,
                    snapshot,
                    &self.agents,
                    self.home.as_deref(),
                    &store,
                )
            })
            .collect();
        let now = Utc::now();
        let snooze = Span::minutes(i64::from(company.autopilot.snooze_minutes));
        let snoozed = plan::snoozed(&store.decided_since(&company.slug, now - snooze)?);
        let input = AutopilotInput {
            company,
            home: self.home.as_deref(),
            repos: &repos,
            over_budget: self.over_budget,
            capped: &self.capped,
            routines_due: &self.routines_due,
            snoozed: &snoozed,
        };
        let planned = plan::plan(&input);
        let total = planned.len();
        let waiting: Vec<String> = store
            .proposals(&company.slug, &[ProposalStatus::Pending], MAX_PENDING)?
            .into_iter()
            .map(|stored| stored.key)
            .collect();
        let (new, stale) = plan::reconcile(planned, &waiting);
        let new: Vec<NewProposal> = new
            .iter()
            .filter_map(|proposal| {
                Some(NewProposal {
                    key: proposal.key(),
                    proposal: serde_json::to_value(proposal).ok()?,
                })
            })
            .collect();
        let queued = store.queue_proposals(&company.slug, &new, now)?;
        let expired = if stale.is_empty() {
            0
        } else {
            store.expire_proposals(&company.slug, Some(&stale), "No longer applies", now)?
        };
        let live = repos
            .iter()
            .flat_map(|repo| &repo.runs)
            .filter(|run| run.live)
            .count();
        let summary = format!(
            "Planned {total} proposal(s) from {} synced repositories with {live} agent(s) \
             working: {queued} new, {expired} expired",
            repos.len()
        );
        Ok((read_rows(&store, &company.slug)?, summary))
    }
}

/// The active company's waiting proposals, then its recent decisions.
fn read_rows(store: &Store, slug: &str) -> ledger::Result<Vec<StoredProposal>> {
    let mut rows = store.proposals(slug, &[ProposalStatus::Pending], MAX_PENDING)?;
    rows.extend(store.proposals(
        slug,
        &[
            ProposalStatus::Approved,
            ProposalStatus::Rejected,
            ProposalStatus::Expired,
            ProposalStatus::Failed,
        ],
        RECENT,
    )?);
    Ok(rows)
}

/// A synced repository as the planner sees it, with each run's review and
/// gate progress read from the ledger. `None` until its worker read it.
fn repo_facts(
    company: &Company,
    path: &str,
    snapshot: &Snapshot,
    agents: &HashMap<String, AgentStatus>,
    home: Option<&Path>,
    store: &Store,
) -> Option<RepoFacts> {
    let info = snapshot.repo.as_ref()?;
    let repo = info.repository.id();
    let rule = company.repo_rule(
        &RepoRef {
            path: Some(Path::new(path)),
            remote: None,
        },
        home,
    );
    let settings = company::gates(company, rule);
    let kinds: Vec<GateKind> = GateKind::ALL
        .into_iter()
        .filter(|kind| kind.enabled(&settings))
        .collect();
    let runs = snapshot
        .runs
        .iter()
        .take(MAX_RUNS)
        .map(|run| {
            let status = snapshot
                .sessions
                .iter()
                .find(|session| session.run_id == run.id && session.host.is_none())
                .and_then(|session| agents.get(&session.pane_id).copied());
            let (live, finished) = activity(run.state, status);
            let owned = run.owner == Owner::HerdrGpui;
            let meta = owned
                .then(|| store.meta(Some(repo), &run.id).ok().flatten())
                .flatten();
            let review = meta.as_ref().map(|meta| meta.review);
            let gates = if owned && finished && review == Some(ReviewState::Running) {
                progress(store, repo, &run.id, &kinds)
            } else {
                GateProgress::NotStarted
            };
            RunFacts {
                id: run.id.clone(),
                item_key: run.item_key.clone(),
                branch: run
                    .workspace
                    .as_ref()
                    .map(|workspace| workspace.branch.clone()),
                member: meta.and_then(|meta| meta.meta.member_id),
                owned,
                live,
                finished,
                review,
                gates,
            }
        })
        .collect();
    Some(RepoFacts {
        path: path.to_owned(),
        items: snapshot.items.clone(),
        runs,
        gates: !kinds.is_empty(),
    })
}

/// Whether a run's agent is working, and whether it finished: the run
/// completed, or its agent went idle or done after starting.
pub(crate) fn activity(state: RunState, agent: Option<AgentStatus>) -> (bool, bool) {
    let starting = matches!(state, RunState::Provisioning | RunState::Starting);
    let finished = state == RunState::Completed
        || (!starting && matches!(agent, Some(AgentStatus::Idle | AgentStatus::Done)));
    let active = matches!(
        state,
        RunState::Provisioning | RunState::Starting | RunState::Running | RunState::NeedsInput
    );
    (active && !finished, finished)
}

/// How far `run`'s enabled gates got, from its timeline.
fn progress(store: &Store, repo: uuid::Uuid, run: &str, kinds: &[GateKind]) -> GateProgress {
    let query = Query {
        repo: Some(repo),
        run: run.to_owned(),
        after: None,
        limit: MAX_ROWS,
    };
    let Ok(entries) = store.timeline(&query) else {
        return GateProgress::Underway;
    };
    let states: Vec<GateState> = kinds
        .iter()
        .map(|kind| gates::from_entries(&entries, *kind))
        .collect();
    if states
        .iter()
        .all(|state| matches!(state, GateState::Passed { .. }))
    {
        GateProgress::Passed
    } else if states.iter().all(|state| *state == GateState::Pending) {
        GateProgress::NotStarted
    } else {
        GateProgress::Underway
    }
}

/// Applies what planning found, and records a changed plan or budget pause.
fn apply(gathered: Gathered, cx: &mut App) {
    let Gathered {
        slug,
        over_budget,
        rows,
        summary,
    } = gathered;
    let (budget, changed) = cx.update_global::<Autopilot, _>(|autopilot, _| {
        if let Some(rows) = rows {
            autopilot.queue.company = slug.clone();
            autopilot.queue.rows = rows.into_iter().map(Row::from).collect();
        }
        let budget = autopilot.budget(&slug, over_budget);
        let changed = summary.filter(|summary| autopilot.summaries.get(&slug) != Some(summary));
        if let Some(summary) = &changed {
            autopilot.summaries.insert(slug.clone(), summary.clone());
        }
        (budget, changed)
    });
    if let Some((kind, reason)) = budget {
        record(&slug, kind, reason);
    }
    if let Some(summary) = changed {
        record(&slug, TimelineKind::AutopilotPlan, &summary);
    }
    cx.refresh_windows();
    super::auto::run(&slug, cx);
}

/// Reads the active company's queue again, off the UI thread.
pub(crate) fn refresh_queue(cx: &mut App) {
    let Some(path) = cx
        .try_global::<Autopilot>()
        .map(|autopilot| autopilot.ledger.clone())
    else {
        return;
    };
    let slug = company::active(cx).slug.clone();
    let reading = slug.clone();
    let task = cx.background_executor().spawn(async move {
        match Store::open_read(&path)? {
            Some(store) => read_rows(&store, &reading),
            None => Ok(Vec::new()),
        }
    });
    cx.spawn(async move |cx| match task.await {
        Ok(rows) => cx.update(|cx| {
            cx.update_global::<Autopilot, _>(|autopilot, _| {
                autopilot.queue.company = slug;
                autopilot.queue.rows = rows.into_iter().map(Row::from).collect();
            });
            cx.refresh_windows();
        }),
        Err(error) => tracing::warn!(%error, "Cannot read the autopilot queue"),
    })
    .detach();
}
