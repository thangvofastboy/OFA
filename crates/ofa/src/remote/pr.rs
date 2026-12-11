//! `GET /api/pr`: the focused workspace's pull request and its checks, for the
//! phone's overview. It reads the window's PR cache, which the desktop keeps
//! fresh for its own sidebar and title bar, so a phone polling costs GitHub
//! nothing and never starts a lookup. Everything here is remote text, so each
//! string is clipped and the check list is capped.

use super::api::Failure;
use crate::{
    HerdrWindow,
    pull_request::{
        MergeMethod, MergeState, Outcome, PullRequest, ReviewDecision, State, workspace_input,
    },
    window::Flash,
};
use gpui::App;
use secrecy::SecretString;
use serde_json::{Value, json};
use std::sync::Arc;

/// The most checks sent; the counts still cover every one.
const MAX_CHECKS: usize = 50;
const MAX_TITLE: usize = 200;
const MAX_BRANCH: usize = 200;
const MAX_NAME: usize = 128;

/// The focused workspace's pull request as the phone reads it, or `null`
/// while it has none, the cache has not looked it up yet, or the focused
/// checkout is not one the window looks pull requests up for.
pub(super) fn read(cx: &App) -> Value {
    super::screen::with_frontmost(cx, focused)
        .flatten()
        .unwrap_or(Value::Null)
}

fn focused_pr(view: &HerdrWindow) -> Option<std::cell::Ref<'_, PullRequest>> {
    // Signed out of GitHub, the desktop stops refreshing; a cached pull
    // request would then be served as current, so none is.
    view.pr_profile()?;
    let origin = view.pr_origin()?;
    let snapshot = view.live.snapshot.as_ref()?;
    let workspace = snapshot
        .workspaces
        .iter()
        .find(|workspace| {
            Some(workspace.workspace_id.as_str()) == snapshot.focused_workspace_id.as_deref()
        })
        .or_else(|| {
            snapshot
                .workspaces
                .iter()
                .find(|workspace| workspace.focused)
        })?;
    let input = workspace_input(workspace, &origin).ok()?;
    view.menu.pr_cache.get(&input)
}

fn focused(view: &HerdrWindow) -> Option<Value> {
    let pr = focused_pr(view)?;
    Some(body(&pr))
}

fn clip(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

/// Failures first, then what is still running, so the cap never hides the
/// checks someone came to see.
fn rank(outcome: Outcome) -> u8 {
    match outcome {
        Outcome::Failed => 0,
        Outcome::Pending => 1,
        Outcome::Passed => 2,
        Outcome::Skipped => 3,
    }
}

fn lifecycle(pr: &PullRequest) -> &'static str {
    match pr.state {
        State::Merged => "merged",
        State::Closed => "closed",
        _ if pr.is_draft => "draft",
        _ => "open",
    }
}

fn review(pr: &PullRequest) -> &'static str {
    match pr.review_decision {
        ReviewDecision::Approved => "approved",
        ReviewDecision::ChangesRequested => "changes_requested",
        ReviewDecision::ReviewRequired => "review_required",
        ReviewDecision::None => "none",
    }
}

pub(super) struct CheckLogTarget {
    pub(super) check: String,
    pub(super) owner: String,
    pub(super) repo: String,
    pub(super) job: u64,
    pub(super) token: Arc<SecretString>,
}

pub(super) struct PhoneMergeTarget {
    pub(super) target: crate::pr_actions::Target,
    pub(super) number: u64,
    pub(super) token: Arc<SecretString>,
    pub(super) gate: crate::policy::Gate,
}

pub(super) fn parse_merge_method(name: &str) -> Option<MergeMethod> {
    match name {
        "merge" => Some(MergeMethod::Merge),
        "squash" => Some(MergeMethod::Squash),
        "rebase" => Some(MergeMethod::Rebase),
        _ => None,
    }
}

fn merge_method_name(method: MergeMethod) -> &'static str {
    match method {
        MergeMethod::Merge => "merge",
        MergeMethod::Squash => "squash",
        MergeMethod::Rebase => "rebase",
    }
}

/// Resolves the `index`-th check on the focused PR (sorted identically to [`body`])
/// when it points at a GitHub Actions job log URL.
pub(super) fn check_target(cx: &App, index: usize) -> Result<CheckLogTarget, Failure> {
    super::screen::with_frontmost(cx, |view| {
        let pr =
            focused_pr(view).ok_or_else(|| Failure::NotFound("No cached pull request".into()))?;
        let tokens = view
            .pr_tokens()
            .ok_or_else(|| Failure::Refused("Sign in to GitHub in OFA first".into()))?;
        let mut checks: Vec<(&str, Outcome, Option<&str>)> = pr.check_details().collect();
        checks.sort_by_key(|(_, outcome, _)| rank(*outcome));
        let Some((name, _, Some(url))) = checks.into_iter().take(MAX_CHECKS).nth(index) else {
            return Err(Failure::NotFound("Check log unavailable".into()));
        };
        let Some((owner, repo, job)) = crate::github::check_log::parse_actions_job_url(url) else {
            return Err(Failure::NotFound(
                "Only GitHub Actions job logs can be read here".into(),
            ));
        };
        let token = tokens.for_owner(&owner).clone();
        Ok(CheckLogTarget {
            check: clip(name, MAX_NAME),
            owner,
            repo,
            job,
            token,
        })
    })
    .unwrap_or(Err(Failure::Unavailable))
}

/// Validates and captures everything needed to merge the focused PR with `expected_head`
/// and `method` off the UI thread.
pub(super) fn merge_target(
    cx: &App,
    expected_head: &str,
    method: MergeMethod,
) -> Result<PhoneMergeTarget, Failure> {
    super::screen::with_frontmost(cx, |view| {
        let pr =
            focused_pr(view).ok_or_else(|| Failure::NotFound("No cached pull request".into()))?;
        let tokens = view
            .pr_tokens()
            .ok_or_else(|| Failure::Refused("Sign in to GitHub in OFA first".into()))?;
        let target = crate::pr_actions::Target::try_from(&*pr)
            .map_err(|error| Failure::Refused(error.to_string()))?;
        if pr.is_draft {
            return Err(Failure::Refused(
                "Draft pull requests cannot be merged".into(),
            ));
        }
        if target.head() != expected_head {
            return Err(Failure::Refused(
                "The branch moved since your phone loaded this pull request".into(),
            ));
        }
        if !pr.merge_methods.contains(&method) {
            return Err(Failure::Refused(
                "This repository does not allow that merge method".into(),
            ));
        }
        let token = tokens.for_owner(&target.owner).clone();
        let gate = view.pr_gate(cx);
        Ok(PhoneMergeTarget {
            target,
            number: pr.number,
            token,
            gate,
        })
    })
    .unwrap_or(Err(Failure::Unavailable))
}

pub(super) fn flash(cx: &mut App, text: String) {
    if let Some(handle) = crate::autopilot::windows(cx).into_iter().next() {
        let _ = handle.update(cx, |view, _, cx| {
            view.show_flash(Flash::success(text), cx);
        });
    }
}

/// The pull request's JSON. Its size is bounded: [`MAX_CHECKS`] checks of
/// clipped names, and a log link only where the cache kept an https one.
pub(super) fn body(pr: &PullRequest) -> Value {
    let mut checks: Vec<(&str, Outcome, Option<&str>)> = pr.check_details().collect();
    let count = |wanted| {
        checks
            .iter()
            .filter(|(_, outcome, _)| *outcome == wanted)
            .count()
    };
    let counts = json!({
        "passed": count(Outcome::Passed),
        "failed": count(Outcome::Failed),
        "pending": count(Outcome::Pending),
        "skipped": count(Outcome::Skipped),
    });
    checks.sort_by_key(|(_, outcome, _)| rank(*outcome));
    let truncated = checks.len() > MAX_CHECKS;
    let checks: Vec<Value> = checks
        .into_iter()
        .take(MAX_CHECKS)
        .map(|(name, outcome, url)| {
            let mut check = json!({ "name": clip(name, MAX_NAME), "outcome": outcome.to_string() });
            if let Some(url) = url {
                check["url"] = url.into();
            }
            check
        })
        .collect();
    let merge_methods: Vec<&str> = pr
        .merge_methods
        .iter()
        .copied()
        .map(merge_method_name)
        .collect();
    let mergeable = pr.state == State::Open
        && !pr.is_draft
        && pr.merge_state_status == MergeState::Clean
        && !pr.head_ref_oid.is_empty()
        && !merge_methods.is_empty();
    json!({
        "number": pr.number,
        "url": pr.url,
        "title": clip(&pr.title, MAX_TITLE),
        "state": lifecycle(pr),
        "head": clip(&pr.head_ref_name, MAX_BRANCH),
        "head_oid": pr.head_ref_oid,
        "base": clip(&pr.base_ref_name, MAX_BRANCH),
        "review": review(pr),
        "merge_methods": merge_methods,
        "mergeable": mergeable,
        "merge_reason": pr.merge_state_status.label(),
        "counts": counts,
        "checks": checks,
        "checks_truncated": truncated,
    })
}
