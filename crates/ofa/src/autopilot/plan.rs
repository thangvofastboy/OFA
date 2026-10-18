//! What the supervised autopilot proposes, as pure functions of what the
//! app already knows: the company, each synced repository's issues and
//! runs, the runs' review and gate progress, due routines, the budget, and
//! which proposals the user decided lately. Nothing here reads a file,
//! the network, or the clock.
use super::proposal::{Proposal, Step};
use crate::{
    company::{Company, Member, RepoRef},
    i18n::trf,
    ledger::{ProposalStatus, ReviewState},
    orchestrator::{Item, Provider},
};
use chrono::{DateTime, Local, Utc};
use std::{collections::HashSet, path::Path, sync::Arc};

/// Everything one plan reads.
#[derive(Clone, Debug)]
pub(crate) struct AutopilotInput<'a> {
    pub(crate) company: &'a Company,
    /// What `~` in a repository rule stands for.
    pub(crate) home: Option<&'a Path>,
    pub(crate) repos: &'a [RepoFacts],
    /// The company is at or past its hard budget: no new work is proposed.
    pub(crate) over_budget: bool,
    /// Members who spent their role's cap, who are given no new work.
    pub(crate) capped: &'a HashSet<String>,
    pub(crate) routines_due: &'a [DueRoutine],
    /// Keys of proposals the user decided lately, left alone a while.
    pub(crate) snoozed: &'a HashSet<String>,
}

/// One synced repository, by its main checkout.
#[derive(Clone, Debug, Default)]
pub(crate) struct RepoFacts {
    pub(crate) path: String,
    pub(crate) items: Arc<Vec<Item>>,
    pub(crate) runs: Vec<RunFacts>,
    /// Whether any quality gate is on for it.
    pub(crate) gates: bool,
}

/// One run as the planner sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RunFacts {
    pub(crate) id: String,
    pub(crate) item_key: String,
    pub(crate) branch: Option<String>,
    /// The company member the run works as, from the ledger.
    pub(crate) member: Option<String>,
    /// Dispatched by OFA, so its gates and review are the app's.
    pub(crate) owned: bool,
    /// Its agent is working.
    pub(crate) live: bool,
    /// Its agent finished its turn or the run completed.
    pub(crate) finished: bool,
    /// From the ledger; `None` when the ledger does not know the run.
    pub(crate) review: Option<ReviewState>,
    pub(crate) gates: GateProgress,
}

/// How far a run's quality gates got.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum GateProgress {
    #[default]
    NotStarted,
    /// Running, fixing, failed, or waiting for the user.
    Underway,
    Passed,
}

/// A routine that came due and waits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DueRoutine {
    pub(crate) name: String,
    pub(crate) at: DateTime<Utc>,
}

/// What the autopilot proposes now, in a stable order: finished runs'
/// next steps and merges first, then dispatches, then routines.
pub(crate) fn plan(input: &AutopilotInput<'_>) -> Vec<Proposal> {
    let company = input.company;
    let mut proposals = Vec::new();
    let allowed: Vec<&RepoFacts> = input
        .repos
        .iter()
        .filter(|repo| allowed(company, repo, input.home))
        .collect();
    for repo in &allowed {
        for run in repo.runs.iter().filter(|run| run.owned) {
            if let Some(proposal) = next_step(company, repo, run) {
                push(&mut proposals, input, proposal);
            }
        }
    }
    let live = input
        .repos
        .iter()
        .flat_map(|repo| &repo.runs)
        .filter(|run| run.live)
        .count();
    let limit = usize::try_from(company.autopilot.max_concurrent).unwrap_or(usize::MAX);
    let free = if input.over_budget {
        0
    } else {
        limit.saturating_sub(live)
    };
    let dispatchers: Vec<&Member> = company
        .agents
        .iter()
        .filter(|member| {
            !input.capped.contains(&member.id)
                && company
                    .role(&member.role)
                    .is_some_and(|role| role.permissions.dispatch)
        })
        .collect();
    for (repo, run, to) in handoffs(company, &allowed)
        .into_iter()
        .filter(|(_, _, to)| !input.capped.contains(&to.id))
    {
        if proposals.iter().filter(|p| p.dispatches()).count() >= free {
            break;
        }
        let (Some(branch), Some(found)) = (
            run.branch.clone(),
            repo.items
                .iter()
                .find(|item| item.key.canonical() == run.item_key),
        ) else {
            continue;
        };
        let reason = trf(
            "{} finished run {}; {} takes over to review {}.",
            &[
                &run.member.as_deref().unwrap_or("?"),
                &run.id.chars().take(8).collect::<String>(),
                &to.name,
                &branch,
            ],
        );
        let step = Step::Handoff {
            repo: repo.path.clone(),
            run: run.id.clone(),
            item: run.item_key.clone(),
            branch,
            member: to.id.clone(),
        };
        push(
            &mut proposals,
            input,
            Proposal::new(step, reason, Some(issue(found))),
        );
    }
    let mut turn = 0;
    for (repo, item) in ready_items(company, &allowed) {
        if proposals.iter().filter(|p| p.dispatches()).count() >= free {
            break;
        }
        let Some((member, persona_label)) = assign(&dispatchers, item, &mut turn) else {
            break;
        };
        let step = Step::Dispatch {
            repo: repo.path.clone(),
            item: item.key.canonical(),
            member: member.id.clone(),
            persona: member.persona.map(str::to_owned),
        };
        let open = free - proposals.iter().filter(|p| p.dispatches()).count();
        let label = ready_label(company, item).unwrap_or_default();
        let mut reason = trf(
            "{} is open, unblocked, and labelled {}; {} of {} agent slots are free.",
            &[&item.identifier, &label, &open, &limit],
        );
        reason.push(' ');
        reason.push_str(&match persona_label {
            Some(persona) => trf(
                "{} takes it: their persona {} matches a label.",
                &[&member.name, &persona],
            ),
            None => trf(
                "{} takes it, next in turn among members who may dispatch.",
                &[&member.name],
            ),
        });
        push(
            &mut proposals,
            input,
            Proposal::new(step, reason, Some(issue(item))),
        );
    }
    if !input.over_budget {
        for due in input.routines_due {
            let at = due.at.with_timezone(&Local).format("%H:%M").to_string();
            let step = Step::Routine {
                routine: due.name.clone(),
                due: due.at,
            };
            let reason = trf("Routine {} came due at {}.", &[&due.name, &at]);
            push(&mut proposals, input, Proposal::new(step, reason, None));
        }
    }
    proposals
}

fn push(proposals: &mut Vec<Proposal>, input: &AutopilotInput<'_>, proposal: Proposal) {
    if !input.snoozed.contains(&proposal.key()) {
        proposals.push(proposal);
    }
}

/// Whether the company works in `repo`: every repository when it names
/// none, else one its rules name.
fn allowed(company: &Company, repo: &RepoFacts, home: Option<&Path>) -> bool {
    company.repos.is_empty()
        || company
            .repo_rule(
                &RepoRef {
                    path: Some(Path::new(&repo.path)),
                    remote: None,
                },
                home,
            )
            .is_some()
}

/// What a finished or approved run of OFA's goes on to: its gates,
/// review, or merge.
fn next_step(company: &Company, repo: &RepoFacts, run: &RunFacts) -> Option<Proposal> {
    let short: String = run.id.chars().take(8).collect();
    let branch = run.branch.as_deref().unwrap_or("?");
    let item = repo
        .items
        .iter()
        .find(|item| item.key.canonical() == run.item_key)
        .map(issue);
    match run.review? {
        ReviewState::Running if run.finished && !run.live => {
            let (step, reason) = match (repo.gates, run.gates) {
                (true, GateProgress::NotStarted) => (
                    Step::RunGates {
                        repo: repo.path.clone(),
                        run: run.id.clone(),
                    },
                    trf(
                        "The agent of run {} on {} finished; its quality gates have not run yet.",
                        &[&short, &branch],
                    ),
                ),
                (true, GateProgress::Underway) => return None,
                (true, GateProgress::Passed) => (
                    Step::MarkReady {
                        repo: repo.path.clone(),
                        run: run.id.clone(),
                    },
                    trf(
                        "The agent of run {} on {} finished and its quality gates passed.",
                        &[&short, &branch],
                    ),
                ),
                (false, _) => (
                    Step::MarkReady {
                        repo: repo.path.clone(),
                        run: run.id.clone(),
                    },
                    trf(
                        "The agent of run {} on {} finished; no quality gate is on here.",
                        &[&short, &branch],
                    ),
                ),
            };
            Some(Proposal::new(step, reason, item))
        }
        ReviewState::Approved if company.autopilot.allow_merge => {
            let branch = run.branch.as_deref()?;
            let pull = repo.items.iter().find(|item| {
                open(item)
                    && item
                        .pull_request
                        .as_ref()
                        .is_some_and(|pr| pr.head_ref == branch)
            })?;
            let number = pull.pull_request.as_ref()?.number;
            let method = company.autopilot.merge_method;
            let step = Step::Merge {
                repo: repo.path.clone(),
                run: run.id.clone(),
                branch: branch.to_owned(),
                number,
                method: method.key().to_owned(),
            };
            let reason = trf(
                "Run {} was approved and pull request #{} is open; the company allows merge proposals ({}).",
                &[&short, &number, &method.key()],
            );
            Some(Proposal::new(step, reason, Some(issue(pull))))
        }
        _ => None,
    }
}

/// Finished runs of OFA's whose member has a handoff edge, with the member
/// that takes over: once the gates passed or none is on, and unless that
/// member already has a run on the same item.
fn handoffs<'a>(
    company: &'a Company,
    repos: &[&'a RepoFacts],
) -> Vec<(&'a RepoFacts, &'a RunFacts, &'a Member)> {
    let mut found = Vec::new();
    for repo in repos {
        for run in &repo.runs {
            let Some(from) = run.member.as_deref().filter(|_| {
                run.owned
                    && run.finished
                    && !run.live
                    && run.review == Some(ReviewState::Running)
                    && (!repo.gates || run.gates == GateProgress::Passed)
            }) else {
                continue;
            };
            for edge in company.handoffs.iter().filter(|edge| edge.from == from) {
                let taken = repo.runs.iter().any(|other| {
                    other.item_key == run.item_key && other.member.as_deref() == Some(&edge.to)
                });
                let reviewer = company.member(&edge.to).filter(|member| {
                    company
                        .role(&member.role)
                        .is_some_and(|role| role.permissions.dispatch)
                });
                if let (false, Some(reviewer)) = (taken, reviewer) {
                    found.push((*repo, run, reviewer));
                }
            }
        }
    }
    found
}

/// Ready issues of the allowed repositories, most urgent first: open,
/// unblocked, labelled ready, and with no run recorded for them.
fn ready_items<'a>(company: &Company, repos: &[&'a RepoFacts]) -> Vec<(&'a RepoFacts, &'a Item)> {
    let mut ready: Vec<(&RepoFacts, &Item)> = repos
        .iter()
        .flat_map(|repo| repo.items.iter().map(move |item| (*repo, item)))
        .filter(|(repo, item)| {
            open(item)
                && item.key.source.provider != Provider::Linear
                && item.pull_request.is_none()
                && item.blocked_by.is_empty()
                && ready_label(company, item).is_some()
                && !repo
                    .runs
                    .iter()
                    .any(|run| run.item_key == item.key.canonical())
        })
        .collect();
    ready.sort_by(|(a_repo, a), (b_repo, b)| {
        a.priority
            .unwrap_or(i64::MAX)
            .cmp(&b.priority.unwrap_or(i64::MAX))
            .then(a.created_at.cmp(&b.created_at))
            .then(a_repo.path.cmp(&b_repo.path))
            .then(a.identifier.cmp(&b.identifier))
    });
    ready
}

fn open(item: &Item) -> bool {
    item.state.eq_ignore_ascii_case("open") || item.state.eq_ignore_ascii_case("opened")
}

/// The first of the company's ready labels `item` carries. No ready
/// labels means no issue is ready.
fn ready_label(company: &Company, item: &Item) -> Option<String> {
    company
        .autopilot
        .ready_labels
        .iter()
        .find(|ready| {
            item.labels
                .iter()
                .any(|label| label.trim().eq_ignore_ascii_case(ready.trim()))
        })
        .cloned()
}

/// Who takes `item`: a member whose persona one of its labels names (as
/// `code-reviewer` or `persona:code-reviewer`), else the next in turn.
fn assign<'a>(
    dispatchers: &[&'a Member],
    item: &Item,
    turn: &mut usize,
) -> Option<(&'a Member, Option<&'static str>)> {
    let by_persona = dispatchers.iter().find_map(|member| {
        let persona = member.persona?;
        item.labels
            .iter()
            .map(|label| label.trim().to_lowercase())
            .any(|label| label == persona || label.strip_prefix("persona:") == Some(persona))
            .then_some((*member, Some(persona)))
    });
    if by_persona.is_some() {
        return by_persona;
    }
    let member = dispatchers.get(*turn % dispatchers.len().max(1))?;
    *turn += 1;
    Some((member, None))
}

/// `#12 Title`, as the queue shows an item.
fn issue(item: &Item) -> String {
    format!("{} {}", item.identifier, item.title.trim())
}

/// Splits `planned` against the keys already waiting: the proposals to
/// queue, and the waiting keys the plan no longer makes, which expire.
pub(crate) fn reconcile(
    planned: Vec<Proposal>,
    waiting: &[String],
) -> (Vec<Proposal>, Vec<String>) {
    let keys: HashSet<String> = planned.iter().map(Proposal::key).collect();
    let stale = waiting
        .iter()
        .filter(|key| !keys.contains(*key))
        .cloned()
        .collect();
    let waiting: HashSet<&String> = waiting.iter().collect();
    let new = planned
        .into_iter()
        .filter(|proposal| !waiting.contains(&proposal.key()))
        .collect();
    (new, stale)
}

/// The keys the planner leaves alone: proposals decided within the snooze
/// time, rejected, approved, or failed. An expired one may come back at once.
pub(crate) fn snoozed(decided: &[(String, ProposalStatus)]) -> HashSet<String> {
    decided
        .iter()
        .filter(|(_, status)| {
            matches!(
                status,
                ProposalStatus::Rejected | ProposalStatus::Approved | ProposalStatus::Failed
            )
        })
        .map(|(key, _)| key.clone())
        .collect()
}
