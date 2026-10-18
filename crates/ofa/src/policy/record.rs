//! Deciding and recording: every denial joins the run's timeline as a
//! `denied` entry with its reason, and a user who goes on past the hard
//! budget leaves a `budget_warn` entry.
use super::{Actor, Context, Denied, Grant, Intent, authorize, authorize_push};
use crate::ledger::{self, NewEntry, ReviewState, Store, Subject, TimelineKind};
use std::path::{Path, PathBuf};
use uuid::Uuid;

/// [`authorize`], recording a denial or warning in the app's ledger.
pub(crate) fn check(context: &Context, actor: &Actor, intent: Intent) -> Result<Grant, Denied> {
    check_with(context, actor, intent, |subject, entry| {
        if let Some(ledger) = ledger::global() {
            ledger.record(subject, entry);
        }
    })
}

/// [`authorize`], handing a denial or warning to `record` for the
/// context's subject; nothing is recorded without one.
pub(crate) fn check_with(
    context: &Context,
    actor: &Actor,
    intent: Intent,
    record: impl FnOnce(Subject, NewEntry),
) -> Result<Grant, Denied> {
    let outcome = authorize(context, actor, intent);
    let Some(subject) = context.subject.clone() else {
        return outcome;
    };
    let (kind, reason) = match &outcome {
        Err(denied) => (TimelineKind::Denied, denied.to_string()),
        Ok(grant) => match grant.warning() {
            Some(warning) => (TimelineKind::BudgetWarn, warning.to_string()),
            None => return outcome,
        },
    };
    let payload = serde_json::json!({ "intent": intent.key(), "reason": reason });
    record(subject, NewEntry::now(kind, &actor.name(), payload));
    outcome
}

/// [`authorize_push`] for the pre-push hook, handing a denial to `record`
/// for the context's subject.
pub(crate) fn check_push_with(
    context: &Context,
    member: Option<&str>,
    record: impl FnOnce(Subject, NewEntry),
) -> Result<Grant, Denied> {
    let outcome = authorize_push(context, member);
    if let (Err(denied), Some(subject)) = (&outcome, context.subject.clone()) {
        let actor = member.map_or(Actor::User, |member| Actor::Member(member.to_owned()));
        let payload = serde_json::json!({
            "intent": Intent::PushBranch.key(),
            "reason": denied.to_string(),
            "branch": context.branch,
            "via": "pre-push hook",
        });
        record(
            subject,
            NewEntry::now(TimelineKind::Denied, &actor.name(), payload),
        );
    }
    outcome
}

/// The review state of the run most recently dispatched on `branch` of
/// `repo`, from the ledger at `path`; `None` when unknown. Blocks.
pub(crate) fn read_review(path: &Path, repo: Uuid, branch: &str) -> Option<ReviewState> {
    let store = Store::open_read(path).ok()??;
    Some(store.meta_on_branch(repo, branch).ok()??.review)
}

/// A check that must read the ledger first, prepared on the UI thread and
/// decided on a worker: a merge whose review gate needs the run's review
/// state.
#[derive(Clone, Debug)]
pub(crate) struct Gate {
    pub(crate) actor: Actor,
    pub(crate) context: Context,
    /// The ledger to read a merged branch's review state from.
    pub(crate) ledger: Option<PathBuf>,
}

impl Gate {
    /// The user acting in `context`, with the app's ledger to read.
    pub(crate) fn user(context: Context) -> Self {
        Self {
            actor: Actor::User,
            context,
            ledger: ledger::global().map(|ledger| ledger.path().to_owned()),
        }
    }

    /// Reads what the check needs, then [`check`]s. Blocks: call it off the
    /// UI thread.
    pub(crate) fn check(mut self, intent: Intent) -> Result<Grant, Denied> {
        if intent == Intent::Merge
            && self.context.company.review_gate
            && self.context.review.is_none()
            && let (Some(path), Some(Subject::Branch { repo, branch })) =
                (&self.ledger, &self.context.subject)
        {
            self.context.review = read_review(path, *repo, branch);
        }
        check(&self.context, &self.actor, intent)
    }
}
