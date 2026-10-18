//! Merging an approved run's pull request once the user approved the
//! proposal: the pull request is looked up off the UI thread, its head must
//! still be the run's branch, and the merge goes through `pr_actions`, which
//! checks the policy as the user on its worker, names the head commit it
//! saw, and sends the merge once, never retrying it.
use super::{
    Autopilot, Error,
    decide::settle,
    execute::{Outcome, context, synced},
    sync::window_facts,
};
use crate::{
    company::{self, Company},
    i18n::trf,
    ledger::{ProposalStatus, Subject},
    orchestrator::Provider,
    pr_actions::{self, Actions, Target},
    pull_request::{MergeMethod, PullRequest},
};
use gpui::{App, BorrowAppContext};
use secrecy::SecretString;
use std::sync::Arc;

/// The most merges in flight at once.
const MAX_MERGES: usize = 4;

/// A merge sent to `pr_actions`, until it reports.
pub(crate) struct Job {
    id: i64,
    company: String,
    actions: Actions,
}

impl std::fmt::Debug for Job {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Job")
            .field("id", &self.id)
            .field("company", &self.company)
            .finish_non_exhaustive()
    }
}

/// An approved merge proposal.
pub(super) struct Request {
    pub(super) id: i64,
    pub(super) company: Arc<Company>,
    pub(super) repo: String,
    pub(super) branch: String,
    pub(super) number: u64,
    pub(super) method: String,
}

/// The method `key` names, as GitHub takes it.
fn method(key: &str) -> Option<MergeMethod> {
    Some(match company::MergeMethod::parse(key)? {
        company::MergeMethod::Merge => MergeMethod::Merge,
        company::MergeMethod::Squash => MergeMethod::Squash,
        company::MergeMethod::Rebase => MergeMethod::Rebase,
    })
}

/// Looks the pull request up, then merges it; how it ends is settled on
/// the proposal later.
pub(super) fn start(request: Request, cx: &mut App) -> Result<Outcome, Error> {
    let busy = cx
        .try_global::<Autopilot>()
        .is_some_and(|autopilot| autopilot.merges.len() >= MAX_MERGES);
    if busy {
        return Err(Error::Busy);
    }
    let method = method(&request.method).ok_or_else(|| Error::UnknownMethod {
        method: request.method.clone(),
    })?;
    let snapshot = synced(&request.repo, cx)?;
    let info = snapshot.repo.as_ref().ok_or_else(|| Error::NotSynced {
        repo: request.repo.clone(),
    })?;
    let (owner, name) = info
        .remote
        .as_ref()
        .filter(|remote| {
            remote.source.provider == Provider::Github && remote.source.host == "github.com"
        })
        .and_then(|remote| remote.source.repository.split_once('/'))
        .map(|(owner, name)| (owner.to_owned(), name.to_owned()))
        .ok_or(Error::NotGithub)?;
    let tokens = window_facts(cx).tokens.ok_or(Error::SignIn)?;
    let token = tokens.for_owner(&owner).clone();
    // The merged branch's run decides the review gate.
    let subject = Subject::Branch {
        repo: info.repository.id(),
        branch: request.branch.clone(),
    };
    let policy = context(&request.company, &snapshot, Some(subject), cx);
    let number = request.number;
    let reading = token.clone();
    let lookup = cx.background_executor().spawn(async move {
        crate::pull_request::by_number(&owner, &name, number, &reading, || false, &mut None)
    });
    cx.spawn(async move |cx| {
        let found = lookup.await;
        cx.update(|cx| {
            if let Err(error) = begin(&request, method, token, policy, found, cx) {
                settle(
                    request.id,
                    &request.company.slug,
                    ProposalStatus::Failed,
                    company::describe(&error),
                    cx,
                );
            }
        });
    })
    .detach();
    Ok(Outcome::Handed(trf(
        "Looking up pull request #{} to merge it",
        &[&number],
    )))
}

fn begin(
    request: &Request,
    method: MergeMethod,
    token: Arc<SecretString>,
    mut policy: crate::policy::Context,
    found: crate::Result<Option<PullRequest>>,
    cx: &mut App,
) -> Result<(), Error> {
    let pr = found
        .map_err(|error| Error::PullRequest(Box::new(error)))?
        .ok_or(Error::NoPullRequest {
            number: request.number,
        })?;
    if pr.head_ref_name != request.branch {
        return Err(Error::PullRequestMoved {
            number: request.number,
            branch: request.branch.clone(),
        });
    }
    // The branch merged into decides whether it is protected.
    policy.branch = Some(pr.base_ref_name.clone());
    let target = Target::try_from(&pr).map_err(|error| Error::PullRequest(Box::new(error)))?;
    let mut actions = Actions::default();
    actions.track(Some(target));
    actions
        .start(
            pr_actions::Action::Merge(method),
            &pr.merge_methods,
            token,
            crate::policy::Gate::user(policy),
        )
        .map_err(|error| Error::PullRequest(Box::new(error)))?;
    let job = Job {
        id: request.id,
        company: request.company.slug.clone(),
        actions,
    };
    cx.update_global::<Autopilot, _>(|autopilot, _| autopilot.merges.push(job));
    Ok(())
}

/// Moves each merge on and settles the ones that reported.
pub(super) fn poll(cx: &mut App) {
    if !cx.has_global::<Autopilot>() {
        return;
    }
    let finished: Vec<(i64, String, ProposalStatus, String)> =
        cx.update_global::<Autopilot, _>(|autopilot, _| {
            let mut finished = Vec::new();
            autopilot.merges.retain_mut(|job| {
                job.actions.poll();
                let result = if let Some(outcome) = job.actions.outcome() {
                    (ProposalStatus::Approved, outcome.message.clone())
                } else if let Some(error) = job.actions.error() {
                    (ProposalStatus::Failed, error.to_owned())
                } else {
                    return true;
                };
                finished.push((job.id, job.company.clone(), result.0, result.1));
                false
            });
            finished
        });
    for (id, slug, status, text) in finished {
        settle(id, slug.as_str(), status, text, cx);
    }
}
