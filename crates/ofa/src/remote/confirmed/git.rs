//! Remote confirm targets for outward Git and pull-request actions:
//! `git push`, `pr create`, `pr comment`, `pr review`, and `pr queue`.
//! Every target snapshots the exact commit SHA or PR head OID verified when
//! the ticket was asked for; on redeem, the target is re-verified under a
//! per-checkout lock before running off the UI thread.
use super::{Confirmed, Resolved, Unconfirmable};
use crate::{
    cli::control::PrReviewKind,
    git,
    policy::Gate,
    pr_actions::{self, Target as PrTarget},
    pull_request::Input,
};
use secrecy::SecretString;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Command,
    sync::{Arc, Mutex, OnceLock},
    time::{Duration, Instant},
};

const OPERATION_TIMEOUT: Duration = Duration::from_secs(180);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PushTarget {
    pub(crate) branch: String,
    pub(crate) checkout_path: PathBuf,
    pub(crate) sha: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PrCreateTarget {
    pub(crate) body: String,
    pub(crate) branch: String,
    pub(crate) checkout_path: PathBuf,
    pub(crate) sha: String,
    pub(crate) title: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PrQueueTarget {
    pub(crate) head: String,
    pub(crate) number: u64,
    pub(crate) pr_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PrCommentTarget {
    pub(crate) body: String,
    pub(crate) head: String,
    pub(crate) number: u64,
    pub(crate) pr_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PrReviewTarget {
    pub(crate) body: String,
    pub(crate) head: String,
    pub(crate) kind: PrReviewKind,
    pub(crate) number: u64,
    pub(crate) pr_id: String,
}

/// Snapshot of a focused PR collected on the UI thread for confirm execution.
pub(crate) struct PrSource {
    pub(crate) gate: Gate,
    pub(crate) target: PrTarget,
    pub(crate) token: Arc<SecretString>,
}

fn lock_for(path: &Path) -> Arc<Mutex<()>> {
    static LOCKS: OnceLock<Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>> = OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    guard
        .entry(path.to_owned())
        .or_insert_with(|| Arc::new(Mutex::new(())))
        .clone()
}

fn head_sha(checkout_path: &Path) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(checkout_path)
        .args(["-c", "core.fsmonitor=false", "rev-parse", "-q", "--verify"])
        .arg("HEAD^{commit}")
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let sha = String::from_utf8(output.stdout).ok()?;
    let trimmed = sha.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

fn short_sha(sha: &str) -> &str {
    sha.get(..10).unwrap_or(sha)
}

/// The most characters of a title a confirm shows.
const TITLE_SHOWN: usize = 80;
/// The most characters of a comment or review body a confirm shows.
const BODY_SHOWN: usize = 200;

/// `text` as a confirm quotes it: printable, ending in `…` when cut.
fn quoted(text: &str, max: usize) -> String {
    crate::remote::display_text::excerpt(text, max)
}

/// The checkout's folder name, which a confirm names the repository by.
fn checkout_name(path: &Path) -> String {
    path.file_name()
        .map(|name| quoted(&name.to_string_lossy(), TITLE_SHOWN))
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| quoted(&path.to_string_lossy(), TITLE_SHOWN))
}

/// `owner/repo#number`, shown as data.
fn pr_name(target: &PrTarget) -> String {
    quoted(
        &format!("{}/{}#{}", target.owner, target.repo, target.number),
        TITLE_SHOWN * 2,
    )
}

/// `: "body"`, or nothing for an empty body.
fn quoted_body(body: &str) -> String {
    let shown = quoted(body, BODY_SHOWN);
    if shown.is_empty() {
        String::new()
    } else {
        format!(": \"{shown}\"")
    }
}

fn review_event(kind: PrReviewKind) -> &'static str {
    match kind {
        PrReviewKind::Approve => "APPROVE",
        PrReviewKind::Changes => "REQUEST_CHANGES",
        PrReviewKind::Comment => "COMMENT",
    }
}

pub(crate) fn resolve_push(input: &Input) -> Result<Resolved, Unconfirmable> {
    let path = input.checkout.as_deref().ok_or(Unconfirmable::NoCheckout)?;
    let canonical = Path::new(path)
        .canonicalize()
        .map_err(|_| Unconfirmable::NoCheckout)?;
    let sha = head_sha(&canonical).ok_or(Unconfirmable::NoCheckout)?;
    let text = format!(
        "Push commit {} on branch {} of {} to origin",
        short_sha(&sha),
        quoted(&input.branch, TITLE_SHOWN),
        checkout_name(&canonical)
    );
    Ok(Resolved {
        target: Confirmed::Push(PushTarget {
            branch: input.branch.clone(),
            checkout_path: canonical,
            sha,
        }),
        text,
    })
}

pub(crate) fn resolve_pr_create(
    input: &Input,
    title: Option<String>,
    body: String,
) -> Result<Resolved, Unconfirmable> {
    let path = input.checkout.as_deref().ok_or(Unconfirmable::NoCheckout)?;
    let canonical = Path::new(path)
        .canonicalize()
        .map_err(|_| Unconfirmable::NoCheckout)?;
    let sha = head_sha(&canonical).ok_or(Unconfirmable::NoCheckout)?;
    let label = title
        .as_deref()
        .map(|t| format!(" \"{}\"", quoted(t, TITLE_SHOWN)))
        .unwrap_or_default();
    let text = format!(
        "Push commit {} on branch {} of {} and create a pull request{label}{}",
        short_sha(&sha),
        quoted(&input.branch, TITLE_SHOWN),
        checkout_name(&canonical),
        quoted_body(&body)
    );
    Ok(Resolved {
        target: Confirmed::PrCreate(PrCreateTarget {
            body,
            branch: input.branch.clone(),
            checkout_path: canonical,
            sha,
            title,
        }),
        text,
    })
}

pub(crate) fn resolve_pr_queue(target: &PrTarget) -> Resolved {
    Resolved {
        target: Confirmed::PrQueue(PrQueueTarget {
            head: target.head().to_owned(),
            number: target.number,
            pr_id: target.id().to_owned(),
        }),
        text: format!(
            "Add pull request {} (commit {}) to the merge queue",
            pr_name(target),
            short_sha(target.head())
        ),
    }
}

pub(crate) fn resolve_pr_comment(target: &PrTarget, body: String) -> Resolved {
    let text = format!(
        "Post comment on pull request {}{}",
        pr_name(target),
        quoted_body(&body)
    );
    Resolved {
        target: Confirmed::PrComment(PrCommentTarget {
            body,
            head: target.head().to_owned(),
            number: target.number,
            pr_id: target.id().to_owned(),
        }),
        text,
    }
}

pub(crate) fn resolve_pr_review(target: &PrTarget, kind: PrReviewKind, body: String) -> Resolved {
    let verb = match kind {
        PrReviewKind::Approve => "Approve",
        PrReviewKind::Changes => "Request changes on",
        PrReviewKind::Comment => "Post review comment on",
    };
    let text = format!(
        "{verb} pull request {} at commit {}{}",
        pr_name(target),
        short_sha(target.head()),
        quoted_body(&body)
    );
    Resolved {
        target: Confirmed::PrReview(PrReviewTarget {
            body,
            head: target.head().to_owned(),
            kind,
            number: target.number,
            pr_id: target.id().to_owned(),
        }),
        text,
    }
}

/// Verifies `target` and runs `git push <sha>:refs/heads/<branch>` off the UI thread.
pub(crate) fn run_push(target: &PushTarget, device: &str) -> Result<(), Unconfirmable> {
    let lock = lock_for(&target.checkout_path);
    let _guard = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if head_sha(&target.checkout_path).as_deref() != Some(target.sha.as_str()) {
        return Err(Unconfirmable::Changed);
    }
    let Some(path) = target.checkout_path.to_str() else {
        return Err(Unconfirmable::Failed);
    };
    let deadline = Instant::now() + OPERATION_TIMEOUT;
    if let Err(error) = git::push_sha(path, &target.branch, &target.sha, deadline, &|| false) {
        tracing::warn!(%error, branch = %target.branch, "Confirmed git push failed");
        return Err(Unconfirmable::Failed);
    }
    tracing::info!(
        device,
        branch = %target.branch,
        sha = %short_sha(&target.sha),
        "A paired device confirmed pushing a branch"
    );
    Ok(())
}

/// Verifies `target` and creates a GitHub PR from `<sha>` off the UI thread.
pub(crate) fn run_pr_create(
    target: &PrCreateTarget,
    tokens: Option<&crate::github::Tokens>,
    device: &str,
) -> Result<(), Unconfirmable> {
    let lock = lock_for(&target.checkout_path);
    let _guard = lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if head_sha(&target.checkout_path).as_deref() != Some(target.sha.as_str()) {
        return Err(Unconfirmable::Changed);
    }
    let Some(tokens) = tokens else {
        return Err(Unconfirmable::Failed);
    };
    let Some(path) = target.checkout_path.to_str() else {
        return Err(Unconfirmable::Failed);
    };
    let deadline = Instant::now() + OPERATION_TIMEOUT;
    let failed = |error: crate::Error, partway: bool| {
        tracing::warn!(%error, branch = %target.branch, partway, "Confirmed PR create failed");
        if partway {
            Unconfirmable::FailedPartway
        } else {
            Unconfirmable::Failed
        }
    };
    // The base is known and differs before anything is pushed.
    let spec = git::PrCreate {
        checkout: path,
        branch: &target.branch,
        expected_sha: &target.sha,
        title: target.title.as_deref(),
    };
    let plan =
        git::plan_pr(&spec, tokens, deadline, &|| false).map_err(|error| failed(error, false))?;
    git::push_sha(path, &target.branch, &target.sha, deadline, &|| false)
        .map_err(|error| failed(error, false))?;
    git::open_pr(&plan, &target.body, tokens, &|| false).map_err(|error| failed(error, true))?;
    tracing::info!(
        device,
        branch = %target.branch,
        sha = %short_sha(&target.sha),
        "A paired device confirmed creating a pull request"
    );
    Ok(())
}

pub(crate) fn run_pr_queue(
    target: &PrQueueTarget,
    source: &PrSource,
    device: &str,
) -> Result<(), Unconfirmable> {
    if source.target.id() != target.pr_id || source.target.head() != target.head {
        return Err(Unconfirmable::Changed);
    }
    if let Err(error) = pr_actions::queue_now(&source.target, source.gate.clone(), &source.token) {
        tracing::warn!(%error, number = target.number, "Confirmed PR queue failed");
        return Err(Unconfirmable::Failed);
    }
    tracing::info!(
        device,
        number = target.number,
        "A paired device confirmed enqueueing a pull request"
    );
    Ok(())
}

pub(crate) fn run_pr_comment(
    target: &PrCommentTarget,
    source: &PrSource,
    device: &str,
) -> Result<(), Unconfirmable> {
    if source.target.id() != target.pr_id || source.target.head() != target.head {
        return Err(Unconfirmable::Changed);
    }
    if let Err(error) = pr_actions::comment_now(
        &source.target,
        &target.body,
        source.gate.clone(),
        &source.token,
    ) {
        tracing::warn!(%error, number = target.number, "Confirmed PR comment failed");
        return Err(Unconfirmable::Failed);
    }
    tracing::info!(
        device,
        number = target.number,
        "A paired device confirmed commenting on a pull request"
    );
    Ok(())
}

pub(crate) fn run_pr_review(
    target: &PrReviewTarget,
    source: &PrSource,
    device: &str,
) -> Result<(), Unconfirmable> {
    if source.target.id() != target.pr_id || source.target.head() != target.head {
        return Err(Unconfirmable::Changed);
    }
    if let Err(error) = pr_actions::review_now(
        &source.target,
        review_event(target.kind),
        &target.body,
        source.gate.clone(),
        &source.token,
    ) {
        tracing::warn!(%error, number = target.number, "Confirmed PR review failed");
        return Err(Unconfirmable::Failed);
    }
    tracing::info!(
        device,
        number = target.number,
        event = review_event(target.kind),
        "A paired device confirmed reviewing a pull request"
    );
    Ok(())
}
