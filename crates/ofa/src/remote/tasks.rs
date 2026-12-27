//! The agent dispatch hub on the phone (docs/plans/2026-12-21-agent-dispatch-hub.md):
//!
//! - `GET /api/tasks`: the newest root tasks, each with its tree, without
//!   prompts or reports, and the limits and roles a new task's form offers.
//! - `GET /api/tasks/{id}`: one task with its prompt, report and children.
//! - `POST /api/tasks`: a new root task. The phone's form shows the limits
//!   it sends, and confirming it is the user's one approval for every
//!   sub-agent inside them, as the `ofa task start` dialog is.
//! - `POST /api/tasks/{id}/approve|deny`: the user's answer to a request
//!   over a limit.
//! - `POST /api/tasks/{id}/cancel`: cancels a task and its open sub-tasks
//!   and stops their agents; the phone's confirm sheet is the user's
//!   confirmation.
//! - `GET /api/tasks/{id}/changes`: a local task's work since its base, as
//!   `/api/changes` shows a checkout's.
//! - `POST /api/tasks/{id}/message|retry|pause|resume|limits`: the actions
//!   the phone may confirm under AGENTS.md's 2026-12-22 exceptions. A raise
//!   needs a running root, and a new allowed kind is the computer's alone.
//! - `POST /api/tasks/{id}/tidy`: opens the worktree clean up dialog on the
//!   computer, which confirms it there; the phone never removes a worktree.
//! - `POST /api/tasks/{id}/profile`: restarts a running Claude task's agent
//!   under another claude-swap profile in the same worktree; the phone's
//!   confirm sheet is the user's confirmation (AGENTS.md 2026-12-22).
//!
//! Claude profiles travel by name only: the list carries each profile's
//! name and whether it is disabled, never an email or a file's contents.
//! Approve, re-run and start take an optional `"profile"`: a name, or
//! `"auto"` for the least used one the tree allows.
//!
//! Prompts and reports are as private as the terminal, so every route,
//! reads included, passes `terminal_gate` before its path or body is read.
//! A report is untrusted text from another agent: it is only ever data.
//! The notices this adds to the phone's feed carry a task's id and state,
//! never text an agent wrote.
mod ask;
mod run;

pub(super) use run::{AppAnswer, AppCall, arm, execute, on_app, scan};
#[cfg(test)]
pub(super) use run::{changes, edit, keep_profiles, profile_names, start_target, tree_rows, trees};

use super::{
    api::{
        Api, Failure, MAX_MESSAGE, bounded_id, error, failure_response, json_response, parse_body,
        route_spec::{PreLogin, RouteSpec},
    },
    http::{Method, Request, Response},
};
use crate::ledger::{Limits, Task, TaskState};
use crate::tasks::{Agent, ProfilePick};
use chrono::{DateTime, Utc};
use serde_json::{Map, Value, json};
use std::{collections::HashMap, time::Instant};

/// The longest goal the phone may send, well inside the request body cap.
const MAX_GOAL: usize = 4096;
/// The most characters of a message to a task's agent, as the engine keeps.
const MAX_TEXT: usize = 4096;
/// The longest kind, model and effort names read before they are parsed.
const MAX_KIND: usize = 32;
const MAX_MODEL: usize = 128;
const MAX_EFFORT: usize = 16;
/// The most kinds a new task may allow; more than there are.
const MAX_KINDS: usize = 32;
/// The most Claude profiles a tree may list, as the ledger keeps.
const MAX_PROFILES: usize = 64;
/// The highest limits the phone may set: the desktop dialog's, which
/// `defaults` clamps `[tasks]` to, so the form's defaults always pass.
const MAX_STEP: u64 = crate::tasks::LIMIT_MAX_STEP as u64;
const MAX_TOTAL: u64 = crate::tasks::LIMIT_MAX_TOTAL as u64;
/// One billion dollars, in the ledger's millionths.
const MAX_BUDGET: u64 = 1_000_000_000_000_000;
/// The most characters of a title a list row carries.
const MAX_TITLE: usize = 200;
/// The most seen task states a scan remembers before it starts over.
const MAX_SEEN: usize = 4096;

const START_SHAPE: &str = "Send {\"goal\", \"workspace_id\", \"kind\", \"limits\": {\"max_running\", \
                           \"max_total\", \"max_depth\", \"allowed_kinds\"}}";

/// What a phone asks of the task hub, checked and bounded.
#[derive(Debug)]
pub(crate) enum Call {
    /// Approves task `id`, under the profile picked, or the one it asked for.
    Approve(i64, Option<ProfilePick>),
    Cancel(i64),
    Changes(i64),
    Deny(i64),
    /// Root `id`'s limits from `was`, as the phone showed them, to `new`.
    Limits {
        id: i64,
        was: Limits,
        new: Limits,
        /// The sides that sent no `allowed_profiles`, as an older app.
        omitted: Omitted,
    },
    List,
    Message {
        id: i64,
        text: String,
    },
    Pause(i64),
    /// Restarts task `id`'s agent under another profile.
    Profile(i64, ProfilePick),
    Resume(i64),
    /// Re-runs task `id`, under the profile picked, or the one it asked for.
    Retry(i64, Option<ProfilePick>),
    Show(i64),
    Start(Box<NewRoot>),
    Tidy(i64),
}

/// Which sides of a limits edit sent no `allowed_profiles`. Each takes the
/// stored list, so an older app's edit never widens the list to any.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Omitted {
    pub(crate) was: bool,
    pub(crate) new: bool,
}

/// A new root task as the phone's form confirmed it.
#[derive(Debug)]
pub(crate) struct NewRoot {
    pub(super) agent: Agent,
    pub(super) goal: String,
    /// The endpoint id of the connection the workspace is on; `None` finds
    /// the one connection that holds it.
    pub(super) host: Option<String>,
    pub(super) limits: Limits,
    /// The supervisor's claude-swap profile; `None` picks one.
    pub(super) profile: Option<ProfilePick>,
    pub(super) workspace: String,
}

/// Why a phone's task call did not go through.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    /// The app did not take the call: busy, not answering, or declining.
    #[error("OFA did not take the task call")]
    App(Failure),
    /// Git could not list a task worktree's changes.
    #[error("Could not read the changes of task {id}")]
    Changes {
        id: i64,
        #[source]
        source: Box<crate::Error>,
    },
    #[error(transparent)]
    Engine(#[from] crate::tasks::Error),
    #[error(transparent)]
    Ledger(#[from] crate::ledger::Error),
    #[error("OFA's ledger is not running, so there are no tasks")]
    NoLedger,
    /// A tree's list names a profile claude-swap does not list enabled.
    #[error("claude-swap has no enabled profile {name:?}")]
    NoSuchProfile { name: String },
    #[error("Task {id} is not running; raise its limits on the computer")]
    NotRunning { id: i64 },
    #[error("Task {id} has no worktree on this computer")]
    NoWorktree { id: i64 },
    #[error("Task {id} runs on another host; see its changes on the computer")]
    OnHost { id: i64 },
    #[error("A new task is already starting")]
    Starting,
    #[error(transparent)]
    Unasked(#[from] Unasked),
    // keep-sorted end
}

/// Why the computer did not open a task's dialog for the phone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Unasked {
    // keep-sorted start
    #[error("Open the repository in OFA on the computer")]
    NoWindow,
    #[error("A dialog is open in the orchestrator; close it first")]
    WindowBusy,
    // keep-sorted end
}

impl From<Failure> for Error {
    fn from(failure: Failure) -> Self {
        Self::App(failure)
    }
}

/// Every task route. Reads answer any device and before login; every act
/// waits for login and an approved device.
pub(super) const ROUTES: &[RouteSpec] = &[
    RouteSpec::get("/api/tasks").before_login(PreLogin::Allow),
    RouteSpec::post("/api/tasks"),
    RouteSpec::get("/api/tasks/{id}").before_login(PreLogin::Allow),
    RouteSpec::get("/api/tasks/{id}/changes").before_login(PreLogin::Allow),
    RouteSpec::post("/api/tasks/{id}/approve"),
    RouteSpec::post("/api/tasks/{id}/cancel"),
    RouteSpec::post("/api/tasks/{id}/deny"),
    RouteSpec::post("/api/tasks/{id}/limits"),
    RouteSpec::post("/api/tasks/{id}/message"),
    RouteSpec::post("/api/tasks/{id}/pause"),
    RouteSpec::post("/api/tasks/{id}/profile"),
    RouteSpec::post("/api/tasks/{id}/resume"),
    RouteSpec::post("/api/tasks/{id}/retry"),
    RouteSpec::post("/api/tasks/{id}/tidy"),
];

/// Answers a request under `/api/tasks`, or `None` for any other path.
pub(super) fn route(api: &Api, request: &Request, now: Instant) -> Option<Response> {
    let rest = request
        .path
        .strip_prefix("/api/tasks")
        .filter(|rest| rest.is_empty() || rest.starts_with('/'))?;
    if let Err(denied) = api.terminal_gate(request, now) {
        return Some(denied);
    }
    let get = request.method == Method::Get;
    let call = match (target(rest), get) {
        (None, _) => return Some(error(404, "not_found", "Not found")),
        (Some(Target::All), true) => Call::List,
        (Some(Target::All), false) => match new_root(request) {
            Ok(root) => Call::Start(Box::new(root)),
            Err(refused) => return Some(refused),
        },
        (Some(Target::One(id)), true) => Call::Show(id),
        (Some(Target::One(_)), false) => return Some(error(405, "method", "Use GET")),
        (Some(Target::Act(id, action)), get) => match act(request, id, action, get) {
            Ok(call) => call,
            Err(refused) => return Some(refused),
        },
    };
    Some(match api.backend().tasks(call) {
        Ok(value) => json_response(200, &value),
        Err(failure) => response(failure),
    })
}

enum Target {
    All,
    One(i64),
    Act(i64, Action),
}

/// An action under `/api/tasks/{id}/`; only `changes` is read with GET.
#[derive(Clone, Copy)]
enum Action {
    // keep-sorted start
    Approve,
    Cancel,
    Changes,
    Deny,
    Limits,
    Message,
    Pause,
    Profile,
    Resume,
    Retry,
    Tidy,
    // keep-sorted end
}

impl Action {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "approve" => Self::Approve,
            "cancel" => Self::Cancel,
            "changes" => Self::Changes,
            "deny" => Self::Deny,
            "limits" => Self::Limits,
            "message" => Self::Message,
            "pause" => Self::Pause,
            "profile" => Self::Profile,
            "resume" => Self::Resume,
            "retry" => Self::Retry,
            "tidy" => Self::Tidy,
            _ => return None,
        })
    }
}

/// The task path after `/api/tasks`: empty, `/{id}` or `/{id}/{action}`.
fn target(rest: &str) -> Option<Target> {
    if rest.is_empty() {
        return Some(Target::All);
    }
    let rest = rest.strip_prefix('/')?;
    let (id, action) = match rest.split_once('/') {
        Some((id, action)) => (id, Some(action)),
        None => (rest, None),
    };
    // Digits only: `parse` would take a sign.
    let id = Some(id)
        .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|id| id.parse::<i64>().ok())
        .filter(|id| *id > 0)?;
    Some(match action {
        None => Target::One(id),
        Some(action) => Target::Act(id, Action::parse(action)?),
    })
}

/// Action `action` on task `id`, its body checked and bounded.
fn act(request: &Request, id: i64, action: Action, get: bool) -> Result<Call, Response> {
    Ok(match (action, get) {
        (Action::Changes, true) => Call::Changes(id),
        (Action::Changes, false) => return Err(error(405, "method", "Use GET")),
        (_, true) => return Err(error(405, "method", "Use POST")),
        (Action::Approve, false) => Call::Approve(id, optional_pick(request)?),
        (Action::Cancel, false) => Call::Cancel(id),
        (Action::Deny, false) => Call::Deny(id),
        (Action::Limits, false) => edit_limits(request, id)?,
        (Action::Message, false) => Call::Message {
            id,
            text: message(request)?,
        },
        (Action::Pause, false) => Call::Pause(id),
        (Action::Profile, false) => {
            let shape = || bad("Send {\"profile\": a profile name or \"auto\"}");
            let body = parse_body(request).ok_or_else(shape)?;
            Call::Profile(id, pick(&body)?.ok_or_else(shape)?)
        }
        (Action::Resume, false) => Call::Resume(id),
        (Action::Retry, false) => Call::Retry(id, optional_pick(request)?),
        (Action::Tidy, false) => Call::Tidy(id),
    })
}

/// The text of a message to a task's agent: 1 to 4096 characters.
fn message(request: &Request) -> Result<String, Response> {
    let shape = || bad("Send {\"text\"}: 1 to 4096 characters");
    let body = parse_body(request).ok_or_else(shape)?;
    body.get("text")
        .and_then(Value::as_str)
        .filter(|text| !text.trim().is_empty() && text.chars().count() <= MAX_TEXT)
        .map(str::to_owned)
        .ok_or_else(shape)
}

/// The profile an approve or re-run picks: none without a body or a
/// `"profile"`, so an older app's empty call keeps the asked profile.
fn optional_pick(request: &Request) -> Result<Option<ProfilePick>, Response> {
    if request.body.is_empty() {
        return Ok(None);
    }
    let body = parse_body(request).ok_or_else(|| bad("Send {} or {\"profile\"}"))?;
    pick(&body)
}

/// A body's `"profile"`: `"auto"`, or a name as claude-swap names
/// profiles; `None` when absent or null.
fn pick(body: &Value) -> Result<Option<ProfilePick>, Response> {
    Ok(match body.get("profile") {
        None | Some(Value::Null) => None,
        Some(Value::String(name)) if name == "auto" => Some(ProfilePick::Auto),
        Some(Value::String(name)) if crate::company::valid_name(name) => {
            Some(ProfilePick::Named(name.clone()))
        }
        Some(_) => {
            return Err(bad(
                "profile must be \"auto\" or a claude-swap profile name",
            ));
        }
    })
}

/// A limits edit: `was`, as the phone showed them, and the new `limits`.
/// A new allowed kind is refused here: the AGENTS.md exception lets the
/// phone raise counts, depth and budget, and only the computer adds a kind.
/// The phone may widen the allowed profiles (AGENTS.md 2026-12-22): that is
/// a raise, so it needs a running root as the others do.
fn edit_limits(request: &Request, id: i64) -> Result<Call, Response> {
    let shape = || bad("Send {\"was\": limits, \"limits\": limits}");
    let body = parse_body(request).ok_or_else(shape)?;
    let (was, new) = (
        body.get("was").ok_or_else(shape)?,
        body.get("limits").ok_or_else(shape)?,
    );
    let omits = |side: &Value| side.get("allowed_profiles").is_none_or(Value::is_null);
    let omitted = Omitted {
        was: omits(was),
        new: omits(new),
    };
    let (was, new) = (seen_limits(was)?, limits(new)?);
    if new.adds_kind(&was) {
        return Err(error(
            403,
            "kinds_on_computer",
            "Allow another agent kind from OFA on the computer",
        ));
    }
    Ok(Call::Limits {
        id,
        was,
        new,
        omitted,
    })
}

/// The limits the phone was shown, checked as [`limits`] checks them but
/// with the kinds as sent, so they compare equal to what the ledger holds.
fn seen_limits(value: &Value) -> Result<Limits, Response> {
    let mut seen = limits(value)?;
    // `limits` checked each entry is a known kind of at most 32 bytes.
    seen.allowed_kinds = value["allowed_kinds"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    // `limits` checked each name; kept in the order the ledger stored them.
    seen.allowed_profiles = value["allowed_profiles"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    Ok(seen)
}

fn bad(message: &str) -> Response {
    error(400, "bad_request", message)
}

/// A short text field: `None` when absent or null, an error when it is
/// anything but a string of 1 to `limit` bytes.
fn text<'a>(body: &'a Value, key: &str, limit: usize) -> Result<Option<&'a str>, Response> {
    match body.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if !text.is_empty() && text.len() <= limit => Ok(Some(text)),
        Some(_) => Err(bad(&format!("{key} must be 1 to {limit} bytes of text"))),
    }
}

/// The new root task the phone's form confirmed, every field bounded and
/// parsed, and every limit given explicitly.
fn new_root(request: &Request) -> Result<NewRoot, Response> {
    let body = parse_body(request).ok_or_else(|| bad(START_SHAPE))?;
    let goal = body
        .get("goal")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|goal| !goal.is_empty() && goal.len() <= MAX_GOAL)
        .ok_or_else(|| bad("goal must be 1 to 4096 bytes of text"))?;
    let workspace = body
        .get("workspace_id")
        .and_then(bounded_id)
        .ok_or_else(|| bad(START_SHAPE))?;
    let host = match body.get("host") {
        None | Some(Value::Null) => None,
        Some(host) => Some(bounded_id(host).ok_or_else(|| bad("host must be a device id"))?),
    };
    let kind = text(&body, "kind", MAX_KIND)?.ok_or_else(|| bad(START_SHAPE))?;
    let model = text(&body, "model", MAX_MODEL)?;
    let effort = text(&body, "effort", MAX_EFFORT)?;
    let agent = crate::tasks::resolve(&Default::default(), None, Some(kind), model, effort)
        .map_err(|refused| bad(&clip(&refused.to_string())))?;
    let limits = limits(body.get("limits").ok_or_else(|| bad(START_SHAPE))?)?;
    Ok(NewRoot {
        agent,
        goal: goal.to_owned(),
        host,
        limits,
        profile: pick(&body)?,
        workspace,
    })
}

/// The limits object of a new task: each count within its bounds, the
/// allowed kinds parsed and listed once, the budget optional.
fn limits(limits: &Value) -> Result<Limits, Response> {
    let limits = limits.as_object().ok_or_else(|| bad(START_SHAPE))?;
    let count = |key: &str, max: u64| {
        limits
            .get(key)
            .and_then(Value::as_u64)
            .filter(|value| (1..=max).contains(value))
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| {
                bad(&format!(
                    "limits.{key} must be a whole number from 1 to {max}"
                ))
            })
    };
    let kinds = limits
        .get("allowed_kinds")
        .and_then(Value::as_array)
        .filter(|kinds| kinds.len() <= MAX_KINDS)
        .ok_or_else(|| bad("limits.allowed_kinds must list at most 32 agent kinds"))?;
    let mut allowed_kinds = kinds
        .iter()
        .map(|kind| {
            kind.as_str()
                .filter(|kind| kind.len() <= MAX_KIND)
                .and_then(crate::config::Tasks::parse_kind)
                .map(|kind| kind.name().to_owned())
                .ok_or_else(|| bad("limits.allowed_kinds names an unknown agent kind"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    allowed_kinds.sort();
    allowed_kinds.dedup();
    // Absent or null allows any enabled profile; an edit's caller tells an
    // absent list from an empty one.
    let mut allowed_profiles = match limits.get("allowed_profiles") {
        None | Some(Value::Null) => Vec::new(),
        Some(names) => names
            .as_array()
            .filter(|names| names.len() <= MAX_PROFILES)
            .ok_or_else(|| bad("limits.allowed_profiles must list at most 64 profile names"))?
            .iter()
            .map(|name| {
                name.as_str()
                    .filter(|name| crate::company::valid_name(name))
                    .map(str::to_owned)
                    .ok_or_else(|| bad("limits.allowed_profiles names an invalid profile"))
            })
            .collect::<Result<Vec<_>, _>>()?,
    };
    allowed_profiles.sort();
    allowed_profiles.dedup();
    let budget_micro_usd = match limits.get("budget_micro_usd") {
        None | Some(Value::Null) => None,
        Some(budget) => Some(
            budget
                .as_u64()
                .filter(|budget| *budget <= MAX_BUDGET)
                .and_then(|budget| i64::try_from(budget).ok())
                .ok_or_else(|| {
                    bad("limits.budget_micro_usd must be a whole number of at least 0")
                })?,
        ),
    };
    Ok(Limits {
        max_running: count("max_running", MAX_STEP)?,
        max_total: count("max_total", MAX_TOTAL)?,
        max_depth: count("max_depth", MAX_STEP)?,
        allowed_kinds,
        allowed_profiles,
        budget_micro_usd,
    })
}

fn clip(message: &str) -> String {
    message.chars().take(MAX_MESSAGE).collect()
}

/// The phone's answer to a failed call: a fixed code, and a message that
/// names only task ids, states and the phone's own input. Causes that may
/// hold paths or command output (Git, `herdr`, SQLite) are logged instead.
pub(super) fn response(failure: Error) -> Response {
    use crate::tasks::Error as Engine;
    match failure {
        Error::App(failure) => failure_response(failure),
        Error::NoLedger => error(503, "unavailable", "OFA's task ledger is not running"),
        Error::Starting => error(429, "busy", "A new task is already starting; wait for it"),
        Error::Changes { id, source } => {
            tracing::warn!(id, error = ?source, "A phone could not read a task's changes");
            error(
                502,
                "changes_failed",
                "Could not read the task's changes; see OFA on the computer",
            )
        }
        Error::NoSuchProfile { .. } => bad(&clip(&failure.to_string())),
        Error::NoWorktree { .. } => error(404, "no_worktree", &clip(&failure.to_string())),
        Error::NotRunning { .. } => error(409, "not_running", &clip(&failure.to_string())),
        Error::OnHost { .. } => error(409, "on_host", &clip(&failure.to_string())),
        Error::Unasked(unasked) => {
            let code = match unasked {
                Unasked::NoWindow => "no_window",
                Unasked::WindowBusy => "window_busy",
            };
            error(409, code, &unasked.to_string())
        }
        Error::Ledger(failure) | Error::Engine(Engine::Ledger(failure)) => ledger(&failure),
        Error::Engine(failure) => match &failure {
            Engine::NotFound { .. } => error(404, "not_found", "No such task"),
            Engine::NotWaiting { .. }
            | Engine::NotLaunched { .. }
            | Engine::UnsupportedHost
            | Engine::UnsupportedTarget => error(409, "refused", &clip(&failure.to_string())),
            Engine::AlreadyRetried { .. } => conflict("already_retried", &failure),
            Engine::DependencyNotDone { .. } => conflict("dependency_not_done", &failure),
            Engine::LimitsChanged { .. } => conflict("limits_changed", &failure),
            Engine::NoAllowedProfile { .. } => conflict("no_allowed_profile", &failure),
            Engine::NotOpen { .. } => conflict("not_open", &failure),
            Engine::NotOwnAgent { .. } => conflict("not_own_agent", &failure),
            Engine::NotRetriable { .. } => conflict("not_retriable", &failure),
            Engine::NotRoot { .. } => conflict("not_root", &failure),
            Engine::ParentEnded { .. } => conflict("parent_ended", &failure),
            Engine::ProfileUnavailable { .. } => conflict("profile_unavailable", &failure),
            // A profile switch's refusals name task ids and profile names.
            Engine::ConversationNotShared { .. } => conflict("conversation_not_shared", &failure),
            Engine::NoOtherProfile { .. } => conflict("no_other_profile", &failure),
            Engine::NotClaude { .. } => conflict("not_claude", &failure),
            Engine::OnHost { .. } => conflict("on_host", &failure),
            Engine::SameProfile { .. } => conflict("same_profile", &failure),
            Engine::StopFailed { .. } => conflict("stop_failed", &failure),
            Engine::SwitchInProgress { .. } => conflict("switch_in_progress", &failure),
            Engine::Superseded { .. } => conflict("superseded", &failure),
            // Its cause may hold command output: logged, and only its own
            // line, which says whether the old profile runs again, is sent.
            Engine::SwitchFailed { source, .. } => {
                tracing::warn!(error = ?source, "A phone's profile switch failed");
                error(502, "switch_failed", &clip(&failure.to_string()))
            }
            Engine::RootRetry { .. } => conflict("root_retry", &failure),
            Engine::Effort(_)
            | Engine::InvalidModel(_)
            | Engine::Kind(_)
            | Engine::MessageEmpty
            | Engine::MessageTooLong { .. }
            | Engine::ProfileDisabled { .. }
            | Engine::UnknownProfile { .. }
            | Engine::ZeroLimit { .. } => bad(&clip(&failure.to_string())),
            Engine::Policy(_) => {
                tracing::info!(error = %failure, "A phone's task was refused by the company's rules");
                error(
                    403,
                    "policy",
                    "The company's rules do not allow starting this task; see OFA on the computer",
                )
            }
            _ => {
                tracing::warn!(error = ?failure, "A phone's task call failed");
                error(
                    502,
                    "task_failed",
                    "The task call failed; see OFA on the computer",
                )
            }
        },
    }
}

/// A ledger refusal names task ids and states; any other ledger failure is
/// logged and reported without its cause.
fn ledger(failure: &crate::ledger::Error) -> Response {
    if let crate::ledger::Error::Tasks(refused) = failure {
        return error(409, "refused", &clip(&refused.to_string()));
    }
    tracing::warn!(error = ?failure, "A phone's task call could not use the ledger");
    error(500, "ledger", "OFA's task ledger failed; see its log")
}

/// An engine refusal the phone tells apart by `code`; its message names
/// only task ids and states.
fn conflict(code: &str, refused: &crate::tasks::Error) -> Response {
    error(409, code, &clip(&refused.to_string()))
}

fn millis(at: DateTime<Utc>) -> i64 {
    at.timestamp_millis()
}

/// A task as a list row shows it: no prompt, report, paths, Herdr
/// session, terminal or agent name, and its title clipped. Whether it has a
/// worktree and runs on this computer, never where.
pub(super) fn summary(task: &Task) -> Value {
    json!({
        "id": task.id,
        "root_id": task.root_id,
        "parent_id": task.parent_id,
        "after_id": task.after_id,
        "depth": task.depth,
        "title": task.title.chars().take(MAX_TITLE).collect::<String>(),
        "role": task.role,
        "kind": task.kind,
        "model": task.model,
        "effort": task.effort,
        // claude-swap profile names: the one asked for and the one it runs
        // under. Never an email.
        "profile": task.profile,
        "launch_profile": task.launch_profile,
        "state": task.state.as_str(),
        "reason": task.reason.map(|reason| reason.as_str()),
        "report_status": task.report_status.map(|status| status.as_str()),
        "branch": task.branch,
        "retry_of": task.retry_of,
        "worktree": task.worktree.is_some(),
        "local": task.host.is_none(),
        "pane": task.pane,
        "created_at": millis(task.created_at),
        "started_at": task.started_at.map(millis),
        "updated_at": millis(task.updated_at),
    })
}

/// One task with its prompt and report, which are data, never commands;
/// its root's limits when it is a root; and its children as list rows.
pub(super) fn detail(task: &Task, children: &[Task], limits: Option<&Limits>) -> Value {
    let mut row = summary(task);
    row["prompt"] = json!(task.prompt);
    row["report"] = json!(task.report);
    json!({
        "task": row,
        "limits": limits.map(limits_json),
        "children": children.iter().map(summary).collect::<Vec<_>>(),
    })
}

pub(super) fn limits_json(limits: &Limits) -> Value {
    json!({
        "max_running": limits.max_running,
        "max_total": limits.max_total,
        "max_depth": limits.max_depth,
        "allowed_kinds": limits.allowed_kinds,
        "allowed_profiles": limits.allowed_profiles,
        "budget_micro_usd": limits.budget_micro_usd,
    })
}

/// The state each task was last told to the phone in.
#[derive(Debug, Default)]
pub(crate) struct Seen(HashMap<i64, TaskState>);

/// A notice for the phone: fixed text with a task's id and state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TaskNotice {
    pub(crate) task_id: i64,
    pub(crate) kind: &'static str,
    pub(crate) title: String,
    pub(crate) body: Option<String>,
}

/// The notices `tasks` owe the phone that `seen` has not had: a task
/// waiting for approval, and a root that ended after `since`. Each state
/// of a task is told once, and again only after it left that state.
pub(super) fn due(tasks: &[Task], since: DateTime<Utc>, seen: &mut Seen) -> Vec<TaskNotice> {
    if seen.0.len() > MAX_SEEN {
        seen.0.clear();
    }
    tasks
        .iter()
        .filter_map(|task| {
            let notice = match task.state {
                TaskState::AwaitingApproval => TaskNotice {
                    task_id: task.id,
                    kind: "task_approval",
                    title: format!("Task {} needs your approval", task.id),
                    body: task.reason.map(|reason| reason.as_str().to_owned()),
                },
                state
                    if task.parent_id.is_none()
                        && state.is_terminal()
                        && task.updated_at >= since =>
                {
                    TaskNotice {
                        task_id: task.id,
                        kind: "task_ended",
                        title: format!("Task {} ended", task.id),
                        body: Some(state.as_str().to_owned()),
                    }
                }
                _ => {
                    seen.0.remove(&task.id);
                    return None;
                }
            };
            (seen.0.insert(task.id, task.state) != Some(task.state)).then_some(notice)
        })
        .collect()
}

/// The defaults a new task's form starts from: `[tasks]` limits, the role
/// table and the agent kinds there are.
pub(super) fn defaults(config: &crate::config::Tasks) -> Value {
    let roles: Map<String, Value> = config
        .roles()
        .into_iter()
        .map(|(role, agent)| (role, Value::String(agent)))
        .collect();
    let kinds: Vec<&str> = crate::teleport::AgentKind::ALL
        .iter()
        .map(|kind| kind.name())
        .collect();
    json!({
        "limits": limits_json(&crate::tasks::default_limits(config)),
        "roles": roles,
        "kinds": kinds,
    })
}
