//! `pr`, `pr checks`, `pr comments`, and `pr open`, read from the window's
//! pull request cache. The cache is filled for the selected host's
//! workspaces only, and the review conversation is loaded only for the
//! focused branch, whose pull request the window's actions follow. `pr log`
//! reads one GitHub Actions job's log on a background thread. `pr merge` and
//! `pr queue` only open the window's own dialog, which the user confirms.
use super::{Place, Watches, socket, window_for};
use crate::{
    HerdrWindow,
    browser::WebUrl,
    control::protocol::{
        Caller, ErrorCode, Response,
        hosts::{COMMENTS_WAIT_SECONDS, CheckInfo, CommentInfo, LOG_WAIT_SECONDS, PrInfo, Reply},
    },
    github::check_log::{actions_job, excerpt, job_log},
    menu::PrChange,
    pr_actions::{Comment, Target, queue},
    pull_request::{MergeState, Outcome, PullRequest, ReviewDecision, State, workspace_input},
};
use gpui::{App, Context, Window};
use secrecy::SecretString;
use std::{cell::RefCell, rc::Rc, sync::Arc, time::Duration};

/// What the cache knows of the caller's branch.
enum Lookup {
    Found(Box<PullRequest>),
    /// No pull request, with why when that is not simply the answer.
    Missing(Option<String>),
}

fn lookup(view: &HerdrWindow, caller: &Caller) -> Result<(Place, Lookup), Response> {
    let place = Place::of(view, caller)?;
    if !place.selected(view) {
        return Err(Response::error(
            ErrorCode::InvalidRequest,
            format!(
                "Workspace {} is on {}, and OFA looks up pull requests for the \
                 window's selected host only; run `ofa host select {}` first",
                place.workspace, place.label, place.endpoint
            ),
        ));
    }
    if view.pr_profile().is_none() {
        return Err(Response::error(
            ErrorCode::InvalidRequest,
            "Sign in to GitHub in OFA first",
        ));
    }
    let Some(origin) = view.pr_origin() else {
        return Err(Response::error(
            ErrorCode::Unsupported,
            "OFA looks up pull requests only for this machine's own daemon and saved SSH hosts",
        ));
    };
    let workspace = place.workspace(view).ok_or_else(|| {
        Response::error(
            ErrorCode::WorkspaceNotFound,
            format!("Workspace {} closed", place.workspace),
        )
    })?;
    let input = workspace_input(workspace, &origin)
        .map_err(|error| Response::error(ErrorCode::InvalidRequest, error.to_string()))?;
    let found = match view.menu.pr_cache.lookup(&input) {
        Some((Some(pr), _)) => Lookup::Found(Box::new(pr)),
        Some((None, message)) => Lookup::Missing(message),
        None => Lookup::Missing(Some(
            "OFA is still looking up this branch's pull request; try again shortly".into(),
        )),
    };
    Ok((place, found))
}

fn missing(note: Option<String>) -> Response {
    Response::Host {
        reply: Reply::Pr { pr: None, note },
    }
}

pub(super) fn status(view: &HerdrWindow, caller: &Caller) -> Response {
    match lookup(view, caller) {
        Ok((_, Lookup::Found(pr))) => Response::Host {
            reply: Reply::Pr {
                pr: Some(Box::new(pr_info(&pr))),
                note: None,
            },
        },
        Ok((_, Lookup::Missing(note))) => missing(note),
        Err(response) => response,
    }
}

pub(super) fn pr_info(pr: &PullRequest) -> PrInfo {
    PrInfo {
        number: pr.number,
        url: pr.url.clone(),
        title: pr.title.clone(),
        state: pr.lifecycle().to_owned(),
        draft: pr.is_draft,
        head: pr.head_ref_name.clone(),
        base: pr.base_ref_name.clone(),
        additions: pr.additions,
        deletions: pr.deletions,
        changed_files: pr.changed_files,
        review: (pr.review_decision != ReviewDecision::None).then(|| pr.review().to_owned()),
        merge_status: (pr.merge_state_status != MergeState::Unknown)
            .then(|| pr.merge_status().to_owned()),
        checks: pr
            .check_list()
            .map(|(name, outcome)| CheckInfo {
                name: name.to_owned(),
                outcome: outcome.to_string(),
            })
            .collect(),
    }
}

pub(super) fn comment_info(comment: &Comment) -> CommentInfo {
    CommentInfo {
        author: comment.author.clone(),
        kind: comment.kind.label(),
        created_at: comment.created_at.clone(),
        body: comment.body.clone(),
    }
}

/// Starts loading the conversation of the caller's pull request, when the
/// window's actions already follow it, and returns it. A second follower
/// would race the window's own, so another workspace is refused.
fn start_comments(view: &mut HerdrWindow, caller: &Caller) -> Result<Target, Response> {
    let (place, wanted) = {
        let (place, found) = lookup(view, caller)?;
        let pr = match found {
            Lookup::Found(pr) => pr,
            Lookup::Missing(note) => return Err(missing(note)),
        };
        (place, Target::for_reading(&pr).ok())
    };
    let followed = view
        .pr_actions
        .target()
        .filter(|target| {
            wanted
                .as_ref()
                .is_some_and(|wanted| target.same_pull_request(wanted))
        })
        .cloned();
    let Some(target) = followed.filter(|_| place.focused(view)) else {
        return Err(Response::error(
            ErrorCode::InvalidRequest,
            format!(
                "Comments load for the focused workspace's open pull request; \
                 focus workspace {} first",
                place.workspace
            ),
        ));
    };
    let token = view.pr_token().ok_or_else(|| {
        Response::error(ErrorCode::InvalidRequest, "Sign in to GitHub in OFA first")
    })?;
    view.pr_actions
        .load_comments(token)
        .map_err(|error| Response::error(ErrorCode::Failed, error.to_string()))?;
    Ok(target)
}

/// The answer once the conversation of `wanted` loaded or failed; `None`
/// while it is still loading.
pub(super) fn loaded(view: &HerdrWindow, wanted: &Target) -> Option<Response> {
    let actions = &view.pr_actions;
    if !actions
        .target()
        .is_some_and(|target| target.same_pull_request(wanted))
    {
        return Some(Response::error(
            ErrorCode::Failed,
            "The focused pull request changed while its comments loaded",
        ));
    }
    if actions.loading() {
        return None;
    }
    Some(match (actions.comments_error(), actions.comments()) {
        (Some(error), _) => Response::error(ErrorCode::Failed, error),
        (None, Some(comments)) => Response::Host {
            reply: Reply::Comments {
                comments: comments.iter().map(comment_info).collect(),
            },
        },
        (None, None) => Response::error(ErrorCode::Failed, "The comments did not load"),
    })
}

pub(super) fn comments(
    caller: Caller,
    incoming: socket::Incoming,
    watches: &mut Watches,
    cx: &mut App,
) {
    let handle = match window_for(&caller, cx) {
        Ok(handle) => handle,
        Err(response) => return incoming.respond(response),
    };
    let started = handle
        .update(cx, |view, _, _| start_comments(view, &caller))
        .unwrap_or_else(|_| Err(Response::error(ErrorCode::NoWindow, "The window closed")));
    let wanted = match started {
        Ok(target) => target,
        Err(response) => return incoming.respond(response),
    };
    watches.add(
        incoming,
        Duration::from_secs(COMMENTS_WAIT_SECONDS),
        move |cx| {
            handle
                .read_with(cx, |view, _| loaded(view, &wanted))
                .unwrap_or_else(|_| Some(Response::error(ErrorCode::NoWindow, "The window closed")))
        },
        Response::error(ErrorCode::Timeout, "GitHub did not answer in time"),
        cx,
    );
}

pub(super) fn open(
    view: &mut HerdrWindow,
    caller: &Caller,
    window: &mut Window,
    cx: &mut Context<HerdrWindow>,
) -> Response {
    let (place, url) = match lookup(view, caller) {
        Ok((place, Lookup::Found(pr))) => (place, pr.url.clone()),
        Ok((_, Lookup::Missing(note))) => return missing(note),
        Err(response) => return response,
    };
    let url = match WebUrl::try_from(url.as_str()) {
        Ok(url) => url,
        Err(error) => return Response::error(ErrorCode::InvalidUrl, error.to_string()),
    };
    let how = view.open_workspace_page(&place.endpoint, &place.workspace, url, window, cx);
    super::page_answer(Some(how), || {
        format!("Opened the pull request in workspace {}", place.workspace)
    })
}

/// The job `pr log` reads, with the token for its repository's owner.
struct LogJob {
    check: String,
    id: u64,
    owner: String,
    repo: String,
    token: Arc<SecretString>,
}

/// The check named `check`, or the first failed one with a GitHub Actions
/// log, of the caller's pull request.
fn log_job(view: &HerdrWindow, caller: &Caller, check: Option<&str>) -> Result<LogJob, Response> {
    let pr = match lookup(view, caller)? {
        (_, Lookup::Found(pr)) => pr,
        (_, Lookup::Missing(note)) => return Err(missing(note)),
    };
    let target = Target::for_reading(&pr)
        .map_err(|error| Response::error(ErrorCode::Failed, error.to_string()))?;
    let job_of =
        |url: Option<&str>| url.and_then(|url| actions_job(url, &target.owner, &target.repo));
    let found = pr.check_details().find(|(name, outcome, url)| match check {
        Some(check) => *name == check,
        None => *outcome == Outcome::Failed && job_of(*url).is_some(),
    });
    let Some((name, _, url)) = found else {
        return Err(Response::error(
            ErrorCode::NotFound,
            match check {
                Some(check) => format!("No check named {check}; see `ofa pr checks`"),
                None => "No failed check has a GitHub Actions log".to_owned(),
            },
        ));
    };
    let id = job_of(url).ok_or_else(|| {
        Response::error(
            ErrorCode::Unsupported,
            format!("Check {name} is not a GitHub Actions job; open its link instead"),
        )
    })?;
    let tokens = view.pr_tokens().ok_or_else(|| {
        Response::error(ErrorCode::InvalidRequest, "Sign in to GitHub in OFA first")
    })?;
    Ok(LogJob {
        check: name.to_owned(),
        id,
        token: tokens.for_owner(&target.owner).clone(),
        owner: target.owner,
        repo: target.repo,
    })
}

/// Reads the job's log off the UI thread and answers once it is read.
pub(super) fn log(
    caller: Caller,
    check: Option<String>,
    incoming: socket::Incoming,
    watches: &mut Watches,
    cx: &mut App,
) {
    let handle = match window_for(&caller, cx) {
        Ok(handle) => handle,
        Err(response) => return incoming.respond(response),
    };
    let found = handle
        .read_with(cx, |view, _| log_job(view, &caller, check.as_deref()))
        .unwrap_or_else(|_| Err(Response::error(ErrorCode::NoWindow, "The window closed")));
    let job = match found {
        Ok(job) => job,
        Err(response) => return incoming.respond(response),
    };
    let task = cx.background_executor().spawn(async move {
        match job_log(&job.token, &job.owner, &job.repo, job.id) {
            Ok((log, cut)) => {
                let (excerpt, left_out) = excerpt(&log);
                Response::Host {
                    reply: Reply::Log {
                        check: job.check,
                        excerpt,
                        truncated: cut || left_out,
                    },
                }
            }
            Err(error) => Response::error(ErrorCode::Failed, error.to_string()),
        }
    });
    let slot: Rc<RefCell<Option<Response>>> = Rc::default();
    let filled = slot.clone();
    cx.spawn(async move |_| {
        let response = task.await;
        filled.borrow_mut().replace(response);
    })
    .detach();
    watches.add(
        incoming,
        Duration::from_secs(LOG_WAIT_SECONDS),
        move |_| slot.borrow_mut().take(),
        Response::error(ErrorCode::Timeout, "GitHub did not answer in time"),
        cx,
    );
}

// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/control/server/hosts/pr.rs
// (`ask`, `refusal`). Changes: merge with a chosen method; queue add only; refusals from `pr_actions::queue`.
/// `pr merge` and `pr queue`: opens the Git popup's dialog for the caller's
/// pull request, which must be the focused workspace's, as the popup follows.
/// Nothing is merged or queued until the user confirms there.
pub(super) fn ask(
    view: &mut HerdrWindow,
    caller: &Caller,
    change: PrChange,
    window: &mut Window,
    cx: &mut Context<HerdrWindow>,
) -> Response {
    let (place, pr) = match lookup(view, caller) {
        Ok((place, Lookup::Found(pr))) => (place, pr),
        Ok((_, Lookup::Missing(note))) => return missing(note),
        Err(response) => return response,
    };
    // What the pull request itself rules out comes first: focusing a
    // workspace cannot open a closed one.
    if let Some(reason) = refusal(&pr, change) {
        return Response::error(ErrorCode::InvalidRequest, reason);
    }
    let followed = Target::try_from(&*pr).ok().is_some_and(|wanted| {
        view.pr_actions
            .target()
            .is_some_and(|target| target.same_pull_request(&wanted))
    });
    if !followed || !place.focused(view) {
        return Response::error(
            ErrorCode::InvalidRequest,
            format!(
                "Merging and queueing confirm in the Git popup, which follows the focused \
                 workspace's open pull request; focus workspace {} first",
                place.workspace
            ),
        );
    }
    if !view.ask_pr_change(change, window, cx) {
        return Response::error(
            ErrorCode::WindowBusy,
            "A menu or dialog is open in the window; close it first",
        );
    }
    super::super::work::flows::bring_forward(window, cx);
    let what = match change {
        PrChange::Merge(_) => "merge dialog",
        PrChange::Queue => "merge queue confirmation",
    };
    Response::Done {
        message: format!(
            "Opened the {what} for #{} in OFA; the user confirms there",
            pr.number
        ),
    }
}

/// Why `change` cannot be offered for `pr`, as the command says it.
pub(super) fn refusal(pr: &PullRequest, change: PrChange) -> Option<String> {
    let number = pr.number;
    if pr.state != State::Open {
        return Some(format!("#{number} is not open"));
    }
    if pr.is_draft {
        return Some(format!(
            "#{number} is a draft; mark it ready for review first"
        ));
    }
    match change {
        PrChange::Merge(_) if pr.merge_methods.is_empty() => {
            Some("The repository allows no merge method".into())
        }
        PrChange::Merge(Some(method)) if !pr.merge_methods.contains(&method) => {
            Some(crate::Error::PrMergeMethod.to_string())
        }
        PrChange::Merge(_) => queue::merge_refusal(pr)
            .err()
            .map(|error| error.to_string()),
        PrChange::Queue => queue::queue_refusal(pr)
            .err()
            .map(|error| error.to_string()),
    }
}
