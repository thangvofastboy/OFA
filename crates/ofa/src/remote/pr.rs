//! `GET /api/pr`: the focused workspace's pull request and its checks, for the
//! phone's overview. It reads the window's PR cache, which the desktop keeps
//! fresh for its own sidebar and title bar, so a phone polling costs GitHub
//! nothing and never starts a lookup. Everything here is remote text, so each
//! string is clipped and the check list is capped.
//!
//! The phone also reads a failed check's log and merges the pull request.
//! Both are checked here on the UI thread against the same cached pull
//! request, then sent to GitHub from the HTTP thread: the phone names a check
//! by its place in the list it was sent, never a job or a URL, and a merge
//! names the head commit the phone showed.

use super::api::Failure;
use crate::{
    HerdrWindow,
    github::check_log::actions_job,
    i18n::trf,
    policy::Gate,
    pr_actions::Target,
    pull_request::{
        Input, MergeMethod, MergeState, Outcome, PullRequest, ReviewDecision, State, clean,
        workspace_input,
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
/// A Git object id, in hex.
const MAX_OID: usize = 64;

/// Why a phone's log read or merge did not go through.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    /// The app did not take the call: busy, not answering, or declining.
    #[error("OFA did not take the pull request call")]
    App(Failure),
    /// The policy the desktop's own merge passes refused it.
    #[error(transparent)]
    Denied(Box<crate::Error>),
    #[error(transparent)]
    GitHub(Box<crate::Error>),
    #[error("The branch moved since the phone showed it; look again before merging")]
    HeadMoved,
    #[error("The repository does not allow this merge method")]
    MethodNotAllowed,
    #[error("That check has no GitHub Actions log to read")]
    NoLog,
    #[error("The focused workspace has no pull request OFA can act on")]
    NoPullRequest,
    #[error("OFA's window does not follow this pull request; focus its workspace on the computer")]
    NotFollowed,
    #[error("This pull request cannot be merged now ({reason})")]
    NotMergeable { reason: &'static str },
    // keep-sorted end
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        Self::App(failure)
    }
}

/// The focused workspace's pull request as the phone reads it, or `null`
/// while it has none, the cache has not looked it up yet, or the focused
/// checkout is not one the window looks pull requests up for.
pub(super) fn read(cx: &App) -> Value {
    super::screen::with_frontmost(cx, |view| focused(view, |pr, _| body(pr)))
        .flatten()
        .unwrap_or(Value::Null)
}

/// Runs `with` on the focused workspace's cached pull request and the key it
/// was looked up by.
fn focused<T>(view: &HerdrWindow, with: impl FnOnce(&PullRequest, Input) -> T) -> Option<T> {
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
    Some(with(&pr, input))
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

/// The checks as the phone lists them. A log is asked for by its place here.
fn listed(pr: &PullRequest) -> Vec<(&str, Outcome, Option<&str>)> {
    let mut checks: Vec<_> = pr.check_details().collect();
    checks.sort_by_key(|(_, outcome, _)| rank(*outcome));
    checks.truncate(MAX_CHECKS);
    checks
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

/// How the phone names a merge method.
fn method_key(method: MergeMethod) -> &'static str {
    match method {
        MergeMethod::Merge => "merge",
        MergeMethod::Squash => "squash",
        MergeMethod::Rebase => "rebase",
    }
}

pub(super) fn parse_method(key: &str) -> Option<MergeMethod> {
    MergeMethod::ALL
        .into_iter()
        .find(|method| method_key(*method) == key)
}

/// Why the pull request cannot be merged now, as a code the phone words in
/// its own language; `None` when GitHub reports it mergeable.
pub(super) fn merge_block(pr: &PullRequest) -> Option<&'static str> {
    if pr.state != State::Open {
        return Some("closed");
    }
    if pr.is_draft {
        return Some("draft");
    }
    match pr.merge_state_status {
        MergeState::Clean | MergeState::Unstable | MergeState::HasHooks => None,
        MergeState::Dirty => Some("conflicts"),
        MergeState::Behind => Some("behind"),
        MergeState::Draft => Some("draft"),
        MergeState::Blocked => Some(match pr.review_decision {
            ReviewDecision::ReviewRequired => "review_required",
            ReviewDecision::ChangesRequested => "changes_requested",
            ReviewDecision::Approved | ReviewDecision::None => "blocked",
        }),
        MergeState::Unknown => Some("checking"),
    }
}

/// The pull request's JSON. Its size is bounded: [`MAX_CHECKS`] checks of
/// clipped names, and a log link only where the cache kept an https one.
pub(super) fn body(pr: &PullRequest) -> Value {
    let count = |wanted| {
        pr.check_details()
            .filter(|(_, outcome, _)| *outcome == wanted)
            .count()
    };
    let counts = json!({
        "passed": count(Outcome::Passed),
        "failed": count(Outcome::Failed),
        "pending": count(Outcome::Pending),
        "skipped": count(Outcome::Skipped),
    });
    let repository = Target::for_reading(pr).ok();
    let checks: Vec<Value> = listed(pr)
        .into_iter()
        .map(|(name, outcome, url)| {
            let log = repository
                .as_ref()
                .zip(url)
                .and_then(|(target, url)| actions_job(url, &target.owner, &target.repo))
                .is_some();
            let mut check = json!({
                "name": clip(name, MAX_NAME),
                "outcome": outcome.to_string(),
                "log": log,
            });
            if let Some(url) = url {
                check["url"] = url.into();
            }
            check
        })
        .collect();
    let methods: Vec<&str> = pr.merge_methods.iter().copied().map(method_key).collect();
    let block = merge_block(pr);
    json!({
        "number": pr.number,
        "url": pr.url,
        "title": clip(&pr.title, MAX_TITLE),
        "state": lifecycle(pr),
        "head": clip(&pr.head_ref_name, MAX_BRANCH),
        "head_oid": clip(&pr.head_ref_oid, MAX_OID),
        "base": clip(&pr.base_ref_name, MAX_BRANCH),
        "review": review(pr),
        "counts": counts,
        "checks": checks,
        "checks_truncated": pr.check_details().count() > MAX_CHECKS,
        "merge_methods": methods,
        "mergeable": block.is_none(),
        "merge_block": block,
    })
}

/// The job whose log a phone asks for: check `index` of the list `body` sent.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Job {
    pub(super) check: String,
    pub(super) id: u64,
    pub(super) owner: String,
    pub(super) repo: String,
}

/// Check `index` of `pr`, when it is a GitHub Actions job of the pull
/// request's own repository. Anything else has no log to read.
pub(super) fn log_job(pr: &PullRequest, index: usize) -> Result<Job, Error> {
    let target = Target::for_reading(pr).map_err(|_| Error::NoPullRequest)?;
    let (name, _, url) = listed(pr).into_iter().nth(index).ok_or(Error::NoLog)?;
    let id = url
        .and_then(|url| actions_job(url, &target.owner, &target.repo))
        .ok_or(Error::NoLog)?;
    Ok(Job {
        check: clip(name, MAX_NAME),
        id,
        owner: target.owner,
        repo: target.repo,
    })
}

/// A job's log to read, with the token for its repository's owner.
#[derive(Debug)]
pub(super) struct LogSource {
    job: Job,
    token: Arc<SecretString>,
}

/// On the UI thread: which job check `index` of the focused pull request is.
pub(super) fn log_source(cx: &App, index: usize) -> Result<LogSource, Error> {
    super::screen::with_frontmost(cx, |view| {
        let job = focused(view, |pr, _| log_job(pr, index)).ok_or(Error::NoPullRequest)??;
        let tokens = view.pr_tokens().ok_or(Error::NoPullRequest)?;
        let token = tokens.for_owner(&job.owner).clone();
        Ok(LogSource { job, token })
    })
    .unwrap_or(Err(Error::App(Failure::Unavailable)))
}

/// On the HTTP thread: the end of the job's log, up to its last error.
pub(super) fn read_log(source: &LogSource) -> Result<Value, Error> {
    let job = &source.job;
    let (log, cut) =
        crate::github::check_log::job_log(&source.token, &job.owner, &job.repo, job.id)
            .map_err(|error| Error::GitHub(Box::new(error)))?;
    let (excerpt, left_out) = crate::github::check_log::excerpt(&log);
    Ok(json!({ "check": job.check, "excerpt": excerpt, "truncated": cut || left_out }))
}

/// Whether `pr` may be merged at `head` by `method`, as the phone asks.
pub(super) fn check_merge(pr: &PullRequest, head: &str, method: MergeMethod) -> Result<(), Error> {
    if pr.head_ref_oid.is_empty() || pr.head_ref_oid != head {
        return Err(Error::HeadMoved);
    }
    if let Some(reason) = merge_block(pr) {
        return Err(Error::NotMergeable { reason });
    }
    if !pr.merge_methods.contains(&method) {
        return Err(Error::MethodNotAllowed);
    }
    Ok(())
}

/// A merge the window checked, for the HTTP thread to send.
#[derive(Debug)]
pub(super) struct MergePlan {
    allowed: Vec<MergeMethod>,
    gate: Gate,
    pub(super) input: Input,
    method: MergeMethod,
    pub(super) number: u64,
    target: Target,
    token: Arc<SecretString>,
}

/// On the UI thread: the focused pull request's merge at `head` by
/// `method`, with the policy check the desktop's own merge dialog uses.
pub(super) fn merge_plan(cx: &App, head: &str, method: MergeMethod) -> Result<MergePlan, Error> {
    super::screen::with_frontmost(cx, |view| {
        let (target, input, allowed, number) = focused(view, |pr, input| {
            check_merge(pr, head, method)?;
            let target = Target::try_from(pr).map_err(|_| Error::NoPullRequest)?;
            Ok::<_, Error>((target, input, pr.merge_methods.clone(), pr.number))
        })
        .ok_or(Error::NoPullRequest)??;
        // The gate is built from the pull request the window's own actions
        // follow, so it must be this one at this head; and a merge those
        // actions are already sending is not sent twice.
        if view.pr_actions.target() != Some(&target) {
            return Err(Error::NotFollowed);
        }
        if view.pr_actions.running().is_some() {
            return Err(Error::App(Failure::Busy));
        }
        let token = view.pr_token().ok_or(Error::NoPullRequest)?;
        Ok(MergePlan {
            allowed,
            gate: view.pr_gate(cx),
            input,
            method,
            number,
            target,
            token,
        })
    })
    .unwrap_or(Err(Error::App(Failure::Unavailable)))
}

/// On the HTTP thread: sends the merge once, and whether GitHub merged it
/// (a merge queue accepts it first).
pub(super) fn merge(plan: MergePlan) -> Result<(Value, bool), Error> {
    let (outcome, merged) = crate::pr_actions::merge_now(
        &plan.target,
        plan.method,
        &plan.allowed,
        plan.gate,
        &plan.token,
    )
    .map_err(|error| match error {
        denied @ crate::Error::Policy(_) => Error::Denied(Box::new(denied)),
        error => Error::GitHub(Box::new(error)),
    })?;
    let body = json!({ "merged": merged, "number": plan.number, "message": outcome.message });
    Ok((body, merged))
}

/// On the UI thread: snapshots the focused pull request, gate, and token
/// for a remote-confirmed comment, review, or merge queue action.
pub(super) fn confirm_source(
    cx: &App,
    queue: bool,
) -> Result<super::confirmed::git::PrSource, super::confirmed::Unconfirmable> {
    super::screen::with_frontmost(cx, |view| {
        let target = focused(view, |pr, _| {
            if queue && crate::pr_actions::queue::queue_refusal(pr).is_err() {
                return None;
            }
            Target::try_from(pr).ok().filter(|t| t.writable())
        })
        .flatten()
        .ok_or(super::confirmed::Unconfirmable::NoPullRequest)?;
        let token = view
            .pr_token()
            .ok_or(super::confirmed::Unconfirmable::NoPullRequest)?;
        Ok(super::confirmed::git::PrSource {
            gate: view.pr_gate(cx),
            target,
            token,
        })
    })
    .unwrap_or(Err(super::confirmed::Unconfirmable::NoPullRequest))
}

/// On the UI thread: the focused window's GitHub tokens for `pr create`.
pub(super) fn tokens(cx: &App) -> Option<crate::github::Tokens> {
    super::screen::with_frontmost(cx, |view| view.pr_tokens()).flatten()
}

/// On the UI thread, once a phone merged: says so on the computer and looks
/// the pull request up again.
pub(super) fn announce(cx: &mut App, device: &str, input: Input, merged: bool, number: u64) {
    let device = clean(device);
    let text = if merged {
        trf("Merged #{} from {}", &[&number, &device])
    } else {
        trf(
            "GitHub accepted the merge of #{} from {}; it is not merged yet",
            &[&number, &device],
        )
    };
    tracing::info!(number, merged, device = %device, "A phone merged a pull request");
    let _ = super::desk::with_window(cx, |view, _, cx| {
        view.show_flash(Flash::success(text), cx);
        view.refresh_pr(input);
        Ok(())
    });
}
