// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/control/server/hosts/pr.rs.
// Changes: refusals as a typed error shared by the dialogs and `ofa pr`; GraphQL `enqueuePullRequest`.
//! Adding the focused branch's pull request to its base branch's merge
//! queue, and what rules a merge or a queue entry out before a dialog offers
//! it. Like a merge, the entry names the head commit the user saw, is sent
//! once after the policy check, and is never retried.
use super::{Outcome, Target};
use crate::i18n::trf;
use crate::pull_request::{PullRequest, Verdict};
use serde_json::Value;

pub(super) const ENQUEUE_MUTATION: &str = r#"mutation($id: ID!, $head: GitObjectID!) {
  enqueuePullRequest(input: {pullRequestId: $id, expectedHeadOid: $head}) {
    mergeQueueEntry { position pullRequest { url } }
  }
}"#;

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    // keep-sorted start
    #[error("#{number} is in the merge queue, which merges it")]
    InQueue { number: u64 },
    #[error("not queued: the base branch has no merge queue")]
    NoQueue,
    #[error("#{number} is already in the merge queue")]
    Queued { number: u64 },
    #[error("The stack cannot merge yet: layer {position} (#{number}) is blocked by {reason}")]
    StackBlocked {
        position: u64,
        number: u64,
        reason: &'static str,
    },
    #[error(
        "Not every layer below this pull request in its stack could be read, so what would land is not known; check the stack on GitHub"
    )]
    StackUnread,
    // keep-sorted end
}

/// Why merging `pr` is not offered beyond what its target and the
/// repository's methods say: it waits in the merge queue, or a layer of its
/// stack below it blocks or could not be read.
pub(crate) fn merge_refusal(pr: &PullRequest) -> Result<(), Error> {
    if pr.queue.is_some() {
        return Err(Error::InQueue { number: pr.number });
    }
    match pr.stack().map(|(stack, position)| stack.verdict(position)) {
        Some(Verdict::Blocked {
            position,
            number,
            blocker,
        }) => Err(Error::StackBlocked {
            position,
            number,
            reason: blocker.label(),
        }),
        Some(Verdict::Unread) => Err(Error::StackUnread),
        _ => Ok(()),
    }
}

/// Why adding `pr` to the merge queue is not offered.
pub(crate) fn queue_refusal(pr: &PullRequest) -> Result<(), Error> {
    if !pr.merge_queue {
        return Err(Error::NoQueue);
    }
    if pr.queue.is_some() {
        return Err(Error::Queued { number: pr.number });
    }
    if !pr.stack_known() {
        return Err(Error::StackUnread);
    }
    Ok(())
}

/// Sends the entry once through `send`.
pub(super) fn enqueue(
    target: &Target,
    mut send: impl FnMut(&'static str, &str, Value) -> crate::Result<Value>,
) -> crate::Result<Outcome> {
    let response = send(
        "pr_enqueue",
        ENQUEUE_MUTATION,
        serde_json::json!({"id": target.id, "head": target.head}),
    )?;
    enqueued(&response, target)
}

/// The entry exists once GitHub answered with one for this pull request; a
/// reply without an entry, or naming another pull request, is refused like a
/// merge's.
pub(super) fn enqueued(response: &Value, target: &Target) -> crate::Result<Outcome> {
    let entry = &response["data"]["enqueuePullRequest"]["mergeQueueEntry"];
    if entry["pullRequest"]["url"].as_str() != Some(target.url.as_str()) {
        return Err(crate::Error::PrIdentity);
    }
    Ok(Outcome {
        message: match entry["position"].as_u64().filter(|position| *position > 0) {
            Some(position) => trf(
                "Added #{} to the merge queue at position {}",
                &[&target.number, &position],
            ),
            None => trf("Added #{} to the merge queue", &[&target.number]),
        },
        url: Some(target.url.clone()),
    })
}
