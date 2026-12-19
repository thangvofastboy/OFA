// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-github/src/pull_request/stack/tests.rs.
// Changes: OFA's fixtures; lenient parse, schema check, badge and dialog text.
use super::*;
use crate::pull_request::{
    PullRequest, ReviewDecision, Verdict,
    fetch::{STACK_PROBE, STACKED_FIELDS},
    stack::{Blocker, LAYER_LIMIT, Layer, schema_answer},
};
use serde_json::{Value, json};

/// The lookup fixture with `extra` fields set on its pull request.
pub(super) fn pull_request(extra: Value) -> PullRequest {
    let mut wire = response();
    for (key, value) in extra.as_object().unwrap() {
        wire[0][key] = value.clone();
    }
    parse(&wire.to_string(), "example", "project", "feature")
        .unwrap()
        .unwrap()
}

fn layer(position: u64, number: u64, state: &str, merge: &str, review: Option<&str>) -> Value {
    json!({"position": position, "pullRequest": {
        "number": number, "state": state, "isDraft": false,
        "mergeStateStatus": merge, "reviewDecision": review,
        "commits": {"nodes": [{"commit": {"statusCheckRollup": {"state": "SUCCESS"}}}]}
    }})
}

/// Layer 3 of 4: #1361 merged, #1362 waiting on a review unless `ready`,
/// this one ready, and #1366 a draft.
fn stacked(ready: bool) -> PullRequest {
    let (merge, review) = if ready {
        ("CLEAN", "APPROVED")
    } else {
        ("BLOCKED", "REVIEW_REQUIRED")
    };
    let mut draft = layer(4, 1366, "OPEN", "DRAFT", None);
    draft["pullRequest"]["isDraft"] = true.into();
    pull_request(json!({
        "stackEntry": {"position": 3},
        "stack": {"size": 4, "entries": {"nodes": [
            layer(1, 1361, "MERGED", "UNKNOWN", None),
            layer(2, 1362, "OPEN", merge, Some(review)),
            layer(3, 8, "OPEN", "CLEAN", Some("APPROVED")),
            draft,
        ]}}
    }))
}

fn open_layer(merge: MergeState, review: ReviewDecision, checks: Option<Outcome>) -> Layer {
    Layer {
        position: 1,
        number: 1,
        state: State::Open,
        is_draft: false,
        merge,
        review,
        checks,
    }
}

#[test]
fn the_lowest_blocking_layer_is_what_blocks_the_stack() {
    let pr = stacked(false);
    let (stack, position) = pr.stack().unwrap();
    assert_eq!(position, 3);
    assert_eq!(
        stack.verdict(position),
        Verdict::Blocked {
            position: 2,
            number: 1362,
            blocker: Blocker::ReviewRequired,
        }
    );
    assert_eq!(pr.badge_note().as_deref(), Some("3/4"));
    assert_eq!(
        pr.stack_line().as_deref(),
        Some(
            "The stack has 1 open layer below this one, which may merge with it; layer 2 is blocked by required review"
        )
    );
    let ready = stacked(true);
    let (stack, position) = ready.stack().unwrap();
    assert_eq!(stack.verdict(position), Verdict::Ready { count: 2 });
    assert_eq!(
        ready.stack_line().as_deref(),
        Some("The stack has 1 open layer below this one, which may merge with it")
    );
    // The draft above is not part of what merging layer 3 lands.
    assert_eq!(stack.landing(position).count(), 2);
}

#[test]
fn blockers_report_the_most_fundamental_reason_first() {
    let failed = Some(Outcome::Failed);
    let running = Some(Outcome::Pending);
    let cases = [
        (
            open_layer(MergeState::Dirty, ReviewDecision::ChangesRequested, failed),
            Some(Blocker::Conflicts),
        ),
        (
            open_layer(
                MergeState::Blocked,
                ReviewDecision::ChangesRequested,
                failed,
            ),
            Some(Blocker::ChecksFailed),
        ),
        (
            open_layer(
                MergeState::Blocked,
                ReviewDecision::ChangesRequested,
                running,
            ),
            Some(Blocker::ChangesRequested),
        ),
        (
            open_layer(MergeState::Blocked, ReviewDecision::ReviewRequired, running),
            Some(Blocker::ChecksRunning),
        ),
        (
            open_layer(MergeState::Blocked, ReviewDecision::ReviewRequired, None),
            Some(Blocker::ReviewRequired),
        ),
        (
            open_layer(MergeState::Behind, ReviewDecision::Approved, None),
            Some(Blocker::Behind),
        ),
        (
            open_layer(MergeState::Blocked, ReviewDecision::Approved, None),
            Some(Blocker::Held),
        ),
        (
            open_layer(MergeState::Unknown, ReviewDecision::Approved, None),
            Some(Blocker::Undecided),
        ),
        (
            open_layer(MergeState::Clean, ReviewDecision::Approved, None),
            None,
        ),
    ];
    for (layer, blocker) in cases {
        assert_eq!(layer.blocker(), blocker, "{layer:?}");
    }
    let mut draft = open_layer(MergeState::Dirty, ReviewDecision::None, failed);
    draft.is_draft = true;
    assert_eq!(draft.blocker(), Some(Blocker::Draft));
    draft.state = State::Closed;
    assert_eq!(draft.blocker(), Some(Blocker::Closed));
    draft.state = State::Merged;
    assert_eq!(draft.blocker(), None);
}

#[test]
fn a_layer_this_reader_cannot_see_leaves_the_stack_unread() {
    let mut pr = stacked(true);
    if let Some(stack) = &mut pr.stack {
        stack.layers.retain(|layer| layer.position != 2);
    }
    let (stack, position) = pr.stack().unwrap();
    assert_eq!(stack.verdict(position), Verdict::Unread);
    assert!(!pr.stack_known());
    assert_eq!(
        pr.stack_line().as_deref(),
        Some("not every layer below could be read")
    );
}

#[test]
fn a_malformed_or_absent_stack_is_no_stack_and_the_pull_request_still_reads() {
    for stack in [
        json!(null),
        json!("not a stack"),
        json!({"size": "four"}),
        json!({"size": 4, "entries": 7}),
    ] {
        let pr = pull_request(json!({"stack": stack, "stackEntry": {"position": 1}}));
        assert_eq!(pr.number, 8);
        assert!(pr.stack().is_none());
        assert!(pr.stack_known());
        assert_eq!(pr.badge_note(), None);
        assert_eq!(pr.stack_line(), None);
    }
    // A position outside the stack is not a layer of it.
    let pr = pull_request(json!({
        "stackEntry": {"position": 9},
        "stack": {"size": 4, "entries": {"nodes": []}}
    }));
    assert!(pr.stack().is_none());
}

#[test]
fn stacks_are_asked_for_only_once_github_accepts_their_fields() {
    assert_eq!(
        schema_answer(&Ok(json!({"data": {"viewer": null}}))),
        Some(true)
    );
    assert_eq!(
        schema_answer(&Err(Error::GitHubRejected(
            "Field 'stack' doesn't exist on type 'PullRequest'".into()
        ))),
        Some(false)
    );
    assert_eq!(schema_answer(&Err(Error::GitHubQuery)), Some(false));
    // Not reached: asked again by the next batch.
    assert_eq!(schema_answer(&Err(Error::PrTimeout)), None);
    assert!(STACKED_FIELDS.contains(&format!("entries(first: {LAYER_LIMIT})")));
    assert!(
        STACK_PROBE.contains("pullRequests(first: 0)") && STACK_PROBE.ends_with(STACKED_FIELDS)
    );
}
