//! The user's decisions on the approval queue. Approving first moves the
//! proposal from pending to approved in the ledger, which only one decision
//! can do, and only then carries it out, as the user, through the policy.
//! How that went is recorded on the proposal and in the company's
//! autopilot timeline, and shown in the panel.
use super::{
    Autopilot, Error, Proposal,
    execute::{Outcome, execute},
    state::{record, with_store},
};
use crate::{
    company,
    ledger::{ProposalStatus, TimelineKind},
};
use chrono::Utc;
use gpui::{App, BorrowAppContext};
use std::collections::HashMap;

/// Approves each of `ids` of the active company's queue and carries them
/// out in order.
pub(crate) fn approve(ids: Vec<i64>, cx: &mut App) {
    decide(ids, ProposalStatus::Approved, cx);
}

pub(crate) fn reject(ids: Vec<i64>, cx: &mut App) {
    decide(ids, ProposalStatus::Rejected, cx);
}

/// Rejects every proposal the active company has waiting.
pub(crate) fn reject_all(cx: &mut App) {
    let ids = cx
        .try_global::<Autopilot>()
        .map(|autopilot| autopilot.queue.waiting().map(|row| row.stored.id).collect())
        .unwrap_or_default();
    reject(ids, cx);
}

fn decide(ids: Vec<i64>, status: ProposalStatus, cx: &mut App) {
    let company = company::active(cx);
    let Some(path) = cx
        .try_global::<Autopilot>()
        .filter(|autopilot| autopilot.queue.company == company.slug)
        .map(|autopilot| autopilot.ledger.clone())
    else {
        return;
    };
    // What each proposal says, as the user saw it when deciding.
    let (ids, proposals): (Vec<i64>, HashMap<i64, Option<Proposal>>) = cx
        .update_global::<Autopilot, _>(|autopilot, _| {
            let ids: Vec<i64> = ids
                .into_iter()
                .filter(|id| autopilot.deciding.insert(*id))
                .collect();
            let proposals = autopilot
                .queue
                .rows
                .iter()
                .filter(|row| ids.contains(&row.stored.id))
                .map(|row| (row.stored.id, row.proposal.clone()))
                .collect();
            (ids, proposals)
        });
    if ids.is_empty() {
        return;
    }
    let slug = company.slug.clone();
    let claimed = ids.clone();
    let task = with_store(path, cx, move |store| {
        let now = Utc::now();
        claimed
            .into_iter()
            .map(|id| Ok((id, store.decide_proposal(&slug, id, status, None, now)?)))
            .collect::<crate::ledger::Result<Vec<(i64, bool)>>>()
    });
    cx.spawn(async move |cx| {
        let decided = task.await;
        cx.update(|cx| {
            match decided {
                Ok(decided) => {
                    for (id, won) in decided {
                        if !won {
                            notice(Error::NotPending.to_string(), true, cx);
                        } else if status == ProposalStatus::Approved {
                            let proposal = proposals.get(&id).cloned().flatten();
                            carry_out(id, proposal, &company, cx);
                        } else {
                            note_decision(&company.slug, id, "rejected", cx);
                        }
                    }
                }
                Err(error) => notice(company::describe(&error), true, cx),
            }
            cx.update_global::<Autopilot, _>(|autopilot, _| {
                for id in &ids {
                    autopilot.deciding.remove(id);
                }
            });
            super::runner::refresh_queue(cx);
        });
    })
    .detach();
}

/// Carries out approved proposal `id` and records how it went.
fn carry_out(
    id: i64,
    proposal: Option<Proposal>,
    company: &std::sync::Arc<company::Company>,
    cx: &mut App,
) {
    // An emergency stop between the click and now wins over the approval.
    let stopped = !super::mode(company, cx).proposes();
    let result = match proposal {
        _ if stopped => Err(Error::Stopped),
        Some(proposal) => execute(id, &proposal, company, cx).map(|outcome| (proposal, outcome)),
        None => Err(Error::Unreadable { id }),
    };
    match result {
        Ok((proposal, Outcome::Done(text) | Outcome::Handed(text))) => {
            let line = format!("{}: {text}", crate::i18n::tr(proposal.label()));
            record(
                &company.slug,
                TimelineKind::AutopilotDecision,
                &format!("Approved {}: {text}", proposal.key()),
            );
            settle(id, &company.slug, ProposalStatus::Approved, line, cx);
        }
        Err(error) => {
            let text = company::describe(&error);
            record(
                &company.slug,
                TimelineKind::AutopilotDecision,
                &format!("Approved proposal {id} failed: {text}"),
            );
            settle(id, &company.slug, ProposalStatus::Failed, text, cx);
        }
    }
}

fn note_decision(slug: &str, id: i64, decision: &str, cx: &mut App) {
    record(
        slug,
        TimelineKind::AutopilotDecision,
        &format!("Proposal {id} {decision}"),
    );
    cx.refresh_windows();
}

/// Records that approved proposal `id` of company `slug` ended in `status`
/// with `text`, and shows it.
pub(super) fn settle(id: i64, slug: &str, status: ProposalStatus, text: String, cx: &mut App) {
    let failed = status == ProposalStatus::Failed;
    notice(text.clone(), failed, cx);
    let Some(path) = cx
        .try_global::<Autopilot>()
        .map(|autopilot| autopilot.ledger.clone())
    else {
        return;
    };
    let slug = slug.to_owned();
    let task = with_store(path, cx, move |store| {
        store.settle_proposal(&slug, id, status, &text)
    });
    cx.spawn(async move |cx| {
        if let Err(error) = task.await {
            tracing::warn!(%error, "Cannot record how an approved proposal went");
        }
        cx.update(super::runner::refresh_queue);
    })
    .detach();
}

/// Shows `text` in the panel's outcomes.
pub(super) fn notice(text: String, failed: bool, cx: &mut App) {
    if cx.has_global::<Autopilot>() {
        cx.update_global::<Autopilot, _>(|autopilot, _| autopilot.notice(text, failed));
        cx.refresh_windows();
    }
}
