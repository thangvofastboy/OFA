//! Carrying out a proposal the user approved. Every step acts as
//! [`Actor::User`] and gets its grant from `policy` first: the approval is
//! the user's confirmation, as a dialog's would be, so a `confirm` level
//! passes and `deny`, role, budget, and review checks still refuse.
use super::{
    Autopilot, Error,
    proposal::{Proposal, Step},
    sync::{self, window_facts},
};
use crate::{
    company::{self, Company},
    i18n::{tr, trf},
    ledger::{self, NewEntry, Subject, TimelineKind},
    orchestrator::{Action, Assignment, Snapshot, dispatch_request},
    policy::{self, Actor, Denied, Grant, Intent, Verdict},
};
use gpui::App;
use std::sync::Arc;

/// How carrying out a proposal went, once it did not fail.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    /// Done now.
    Done(String),
    /// Handed to a worker, which reports how it ends in the panel.
    Handed(String),
}

/// Carries out approved proposal `id` of `company`.
pub(super) fn execute(
    id: i64,
    proposal: &Proposal,
    company: &Arc<Company>,
    cx: &mut App,
) -> Result<Outcome, Error> {
    match &proposal.step {
        Step::Dispatch {
            repo,
            item,
            member,
            persona,
        } => dispatch(company, repo, item, member, persona.as_deref(), None, cx),
        Step::Handoff {
            repo,
            item,
            branch,
            member,
            ..
        } => dispatch(company, repo, item, member, None, Some(branch), cx),
        Step::MarkReady { repo, run } => mark_ready(company, repo, run, cx),
        Step::RunGates { run, .. } => run_gates(run, cx),
        Step::Merge {
            repo,
            run: _,
            branch,
            number,
            method,
        } => super::merge::start(
            super::merge::Request {
                id,
                company: company.clone(),
                repo: repo.clone(),
                branch: branch.clone(),
                number: *number,
                method: method.clone(),
            },
            cx,
        ),
        Step::Routine { routine, .. } => {
            crate::routines::open_due(&company.slug, routine, cx)?;
            Ok(Outcome::Done(
                tr("Opened the routine's dispatch dialog; confirm it there").to_owned(),
            ))
        }
    }
}

/// The grant for `intent` as the user, recorded in the ledger when refused.
pub(super) fn grant(context: &policy::Context, intent: Intent) -> Result<Grant, Denied> {
    policy::check(context, &Actor::User, intent)
}

/// What the policy knows of the synced repository `snapshot` shows.
pub(super) fn context(
    company: &Arc<Company>,
    snapshot: &Snapshot,
    subject: Option<Subject>,
    cx: &App,
) -> policy::Context {
    for_member(company, snapshot, subject, None, cx)
}

/// [`context`] for work done as `member`, whose role's spend cap applies.
pub(super) fn for_member(
    company: &Arc<Company>,
    snapshot: &Snapshot,
    subject: Option<Subject>,
    member: Option<&str>,
    cx: &App,
) -> policy::Context {
    let info = snapshot.repo.as_ref();
    policy::Context {
        home: crate::config::home().ok(),
        repo_path: info.map(|info| info.main_root.clone().into()),
        repo_remote: info
            .and_then(|info| info.remote.as_ref())
            .map(|remote| remote.url.clone()),
        member_spend: member.and_then(|member| company::member_spend(company, member, cx)),
        on_behalf_of: member.map(str::to_owned),
        spend: company::spend(company, cx),
        company: company.clone(),
        subject,
        ..policy::Context::default()
    }
}

/// The synced snapshot of `repo`, once its worker read the repository.
pub(super) fn synced(repo: &str, cx: &App) -> Result<Snapshot, Error> {
    cx.try_global::<Autopilot>()
        .and_then(|autopilot| autopilot.workers.snapshot(repo))
        .filter(|snapshot| snapshot.repo.is_some())
        .cloned()
        .ok_or_else(|| Error::NotSynced {
            repo: repo.to_owned(),
        })
}

fn dispatch(
    company: &Arc<Company>,
    repo: &str,
    item: &str,
    member: &str,
    persona: Option<&str>,
    handoff: Option<&str>,
    cx: &mut App,
) -> Result<Outcome, Error> {
    let snapshot = synced(repo, cx)?;
    let found = snapshot
        .items
        .iter()
        .find(|found| found.key.canonical() == item)
        .ok_or_else(|| Error::ItemGone {
            item: item.to_owned(),
        })?;
    let who = company.member(member).ok_or_else(|| Error::UnknownMember {
        member: member.to_owned(),
    })?;
    let kind = who
        .kind
        .or_else(|| {
            snapshot
                .installed
                .as_ref()
                .and_then(|installed| installed.first().copied())
        })
        .ok_or_else(|| Error::NoAgent {
            member: member.to_owned(),
        })?;
    let facts = window_facts(cx);
    let home = crate::config::home().ok();
    let (workspace, _) = crate::routines::workspace_for(repo, &facts.workspaces, home.as_deref())
        .ok_or_else(|| Error::NoWorkspace {
        repo: repo.to_owned(),
    })?;
    let persona = persona
        .and_then(crate::personas::find)
        .map(|found| found.id)
        .or(who.persona);
    let mut request = dispatch_request(
        &snapshot,
        found,
        Assignment {
            company,
            member: Some(member),
            persona,
            kind,
            model: who.model.clone(),
            workspace_id: workspace.workspace_id.clone(),
            home: home.as_deref(),
        },
    );
    if let Some(branch) = handoff {
        request.prompt = crate::orchestrator::compose_handoff(
            found,
            branch,
            persona.and_then(crate::personas::find),
        );
        request.branch = crate::orchestrator::review_branch(found);
        request.base = Some(branch.to_owned());
    }
    let subject = snapshot.repo.as_ref().map(|info| Subject::Run {
        repo: info.repository.id(),
        run: item.to_owned(),
    });
    let context = for_member(company, &snapshot, subject, Some(member), cx);
    let grant = grant(&context, Intent::Dispatch)?;
    let taken = cx
        .try_global::<Autopilot>()
        .and_then(|autopilot| autopilot.workers.service(repo))
        .is_some_and(|service| service.act(grant, Action::Dispatch(Box::new(request))));
    if !taken {
        return Err(Error::Busy);
    }
    Ok(Outcome::Handed(trf(
        "Starting {} on {}",
        &[&who.name, &found.identifier],
    )))
}

fn mark_ready(
    company: &Arc<Company>,
    repo: &str,
    run: &str,
    cx: &mut App,
) -> Result<Outcome, Error> {
    let snapshot = synced(repo, cx)?;
    let ledger = ledger::global().ok_or(Error::NoLedger)?;
    let subject = snapshot
        .repo
        .as_ref()
        .map(|info| Subject::Run {
            repo: info.repository.id(),
            run: run.to_owned(),
        })
        .ok_or_else(|| Error::NotSynced {
            repo: repo.to_owned(),
        })?;
    let context = context(company, &snapshot, Some(subject.clone()), cx);
    let grant = grant(&context, Intent::Review(Verdict::Ready))?;
    let payload = serde_json::json!({ "verdict": Verdict::Ready.stored() });
    ledger.record(
        subject,
        NewEntry::now(TimelineKind::ReviewVerdict, &grant.actor().name(), payload),
    );
    Ok(Outcome::Done(tr("Marked ready for review").to_owned()))
}

/// Starts run `run`'s gates in the window whose orchestrator lists it;
/// the gates ask the policy for each step as the user.
fn run_gates(run: &str, cx: &mut App) -> Result<Outcome, Error> {
    for handle in sync::windows(cx) {
        let started = handle.update(cx, |view, _, cx| view.start_all_gates(run, cx));
        if let Ok(Some(started)) = started {
            started?;
            return Ok(Outcome::Done(tr("Quality gates started").to_owned()));
        }
    }
    Err(Error::NoGateView)
}
