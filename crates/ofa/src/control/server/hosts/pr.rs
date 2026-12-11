//! `pr`, `pr checks`, `pr comments`, and `pr open`, read from the window's
//! pull request cache. The cache is filled for the selected host's
//! workspaces only, and the review conversation is loaded only for the
//! focused branch, whose pull request the window's actions follow.
use super::{Place, Watches, socket, window_for};
use crate::{
    HerdrWindow,
    browser::WebUrl,
    control::protocol::{
        Caller, ErrorCode, Response,
        hosts::{COMMENTS_WAIT_SECONDS, CheckInfo, CommentInfo, PrInfo, Reply},
    },
    pr_actions::{Comment, Target},
    pull_request::{MergeState, Outcome, PullRequest, ReviewDecision, workspace_input},
};
use gpui::{App, Context, Window};
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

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

struct PreparedLog {
    check: String,
    owner: String,
    repo: String,
    job: u64,
    token: Arc<secrecy::SecretString>,
}

fn prepare_log(
    view: &HerdrWindow,
    caller: &Caller,
    check_query: Option<&str>,
) -> Result<PreparedLog, Response> {
    let (_, found) = lookup(view, caller)?;
    let pr = match found {
        Lookup::Found(pr) => pr,
        Lookup::Missing(note) => return Err(missing(note)),
    };
    let tokens = view.pr_tokens().ok_or_else(|| {
        Response::error(ErrorCode::InvalidRequest, "Sign in to GitHub in OFA first")
    })?;
    let checks: Vec<(&str, Outcome, Option<&str>)> = pr.check_details().collect();
    let picked = if let Some(query) = check_query {
        let lower = query.to_ascii_lowercase();
        checks
            .iter()
            .find(|(name, _, _)| name.eq_ignore_ascii_case(query))
            .or_else(|| {
                checks
                    .iter()
                    .find(|(name, _, _)| name.to_ascii_lowercase().contains(&lower))
            })
            .copied()
            .ok_or_else(|| {
                Response::error(
                    ErrorCode::NotFound,
                    format!("Check {query:?} not found on pull request #{}", pr.number),
                )
            })?
    } else {
        checks
            .iter()
            .find(|(_, outcome, url)| {
                *outcome == Outcome::Failed
                    && url
                        .and_then(crate::github::check_log::parse_actions_job_url)
                        .is_some()
            })
            .or_else(|| {
                checks.iter().find(|(_, _, url)| {
                    url.and_then(crate::github::check_log::parse_actions_job_url)
                        .is_some()
                })
            })
            .copied()
            .ok_or_else(|| {
                if checks
                    .iter()
                    .any(|(_, outcome, _)| *outcome == Outcome::Failed)
                {
                    Response::error(
                        ErrorCode::Unsupported,
                        "Only GitHub Actions job logs can be read here",
                    )
                } else {
                    Response::error(
                        ErrorCode::NotFound,
                        "No GitHub Actions check logs found on this pull request",
                    )
                }
            })?
    };
    let (name, _, url) = picked;
    let Some((owner, repo, job)) = url.and_then(crate::github::check_log::parse_actions_job_url)
    else {
        return Err(Response::error(
            ErrorCode::Unsupported,
            "Only GitHub Actions job logs can be read here",
        ));
    };
    let token = tokens.for_owner(&owner).clone();
    Ok(PreparedLog {
        check: name.to_owned(),
        owner,
        repo,
        job,
        token,
    })
}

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
    let prepared = match handle
        .read_with(cx, |view, _| prepare_log(view, &caller, check.as_deref()))
        .unwrap_or_else(|_| Err(Response::error(ErrorCode::NoWindow, "The window closed")))
    {
        Ok(prepared) => prepared,
        Err(response) => return incoming.respond(response),
    };
    let slot: Arc<Mutex<Option<Response>>> = Arc::new(Mutex::new(None));
    let filled = slot.clone();
    let spawned = std::thread::Builder::new()
        .name("ofa-pr-log".into())
        .spawn(move || {
            let response = match crate::github::check_log::job_log(
                &prepared.token,
                &prepared.owner,
                &prepared.repo,
                prepared.job,
            ) {
                Ok(raw) => {
                    let (excerpt, truncated) = crate::github::check_log::excerpt(&raw);
                    Response::Host {
                        reply: Reply::PrLog {
                            check: prepared.check,
                            excerpt,
                            truncated,
                        },
                    }
                }
                Err(error) => Response::error(ErrorCode::Failed, error.to_string()),
            };
            let mut guard = filled
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *guard = Some(response);
        });
    if let Err(error) = spawned {
        return incoming.respond(Response::error(ErrorCode::Failed, error.to_string()));
    }
    watches.add(
        incoming,
        Duration::from_secs(COMMENTS_WAIT_SECONDS),
        move |_| {
            slot.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take()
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

pub(super) fn merge(
    view: &mut HerdrWindow,
    caller: &Caller,
    method: Option<&str>,
    cx: &mut Context<HerdrWindow>,
) -> Response {
    let (place, found) = match lookup(view, caller) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let pr = match found {
        Lookup::Found(pr) => pr,
        Lookup::Missing(note) => return missing(note),
    };
    if !place.focused(view) {
        return Response::error(
            ErrorCode::InvalidRequest,
            format!(
                "Merging opens the dialog for the focused workspace's pull request; focus workspace {} first",
                place.workspace
            ),
        );
    }
    let parsed_method = match method {
        Some("merge") => Some(crate::pull_request::MergeMethod::Merge),
        Some("squash") => Some(crate::pull_request::MergeMethod::Squash),
        Some("rebase") => Some(crate::pull_request::MergeMethod::Rebase),
        Some(other) => {
            return Response::error(
                ErrorCode::InvalidRequest,
                format!("Unknown merge method {other:?}; expected merge, squash, or rebase"),
            );
        }
        None => None,
    };
    match view.open_pr_merge_with(parsed_method) {
        Ok(()) => {
            cx.notify();
            Response::done(format!(
                "Opened merge dialog for pull request #{}",
                pr.number
            ))
        }
        Err(error) => Response::error(ErrorCode::Failed, error.to_string()),
    }
}

pub(super) fn queue(
    view: &mut HerdrWindow,
    caller: &Caller,
    cx: &mut Context<HerdrWindow>,
) -> Response {
    let (place, found) = match lookup(view, caller) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let pr = match found {
        Lookup::Found(pr) => pr,
        Lookup::Missing(note) => return missing(note),
    };
    if !place.focused(view) {
        return Response::error(
            ErrorCode::InvalidRequest,
            format!(
                "Queueing opens the dialog for the focused workspace's pull request; focus workspace {} first",
                place.workspace
            ),
        );
    }
    match view.open_pr_queue() {
        Ok(()) => {
            cx.notify();
            Response::done(format!(
                "Opened merge queue dialog for pull request #{}",
                pr.number
            ))
        }
        Err(refusal) => Response::error(ErrorCode::InvalidRequest, refusal.to_string()),
    }
}
