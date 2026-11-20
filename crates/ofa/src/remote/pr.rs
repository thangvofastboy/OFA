//! `GET /api/pr`: the focused workspace's pull request and its checks, for the
//! phone's overview. It reads the window's PR cache, which the desktop keeps
//! fresh for its own sidebar and title bar, so a phone polling costs GitHub
//! nothing and never starts a lookup. Everything here is remote text, so each
//! string is clipped and the check list is capped.

use crate::{
    HerdrWindow,
    pull_request::{Outcome, PullRequest, ReviewDecision, State, workspace_input},
};
use gpui::App;
use serde_json::{Value, json};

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

fn focused(view: &HerdrWindow) -> Option<Value> {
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
    let pr = view.menu.pr_cache.get(&input)?;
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
    json!({
        "number": pr.number,
        "url": pr.url,
        "title": clip(&pr.title, MAX_TITLE),
        "state": lifecycle(pr),
        "head": clip(&pr.head_ref_name, MAX_BRANCH),
        "base": clip(&pr.base_ref_name, MAX_BRANCH),
        "review": review(pr),
        "counts": counts,
        "checks": checks,
        "checks_truncated": truncated,
    })
}
