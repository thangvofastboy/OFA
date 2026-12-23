//! Phase-3 desktop-backed dev-loop & PC app control endpoints for paired phones:
//! - App layout state, theme switcher, and ring bell (`GET /api/app/state`,
//!   `POST /api/app/theme`, `POST /api/app/bell`)
//! - Caffeine control (`GET`/`POST /api/caffeine`)
//! - Claude session activity (`GET /api/claude/activity`) and the listed
//!   agents' sub-agents (`POST /api/claude/sub_agents`)
//! - Estimated agent cost (`GET /api/cost`)
//! - Checkpoints (`GET`/`POST /api/checkpoints`, `GET /api/checkpoints/diff`)
//! - PR stack (`GET /api/pr/stack`)
//! - Notebook (`GET`/`POST /api/notebook{,/toggle,/delete}`)
//! - Repository lessons (`GET`/`POST /api/lessons`)
//! - Security alerts & Quality gates (`GET /api/security`, `GET /api/gates`)
//! - Inline diff review feedback (`POST /api/review/feedback`)
//! - Quick clipboard sync (`GET`/`POST /api/clipboard`)
//!
//! File reads, Git commands, and SQLite reads live in [`read`] and execute on
//! the HTTP worker thread; the UI thread only handles non-blocking in-memory
//! state and keystroke queuing.

pub(in crate::remote) mod pc;
mod read;
pub(in crate::remote) mod sub_agents;

use super::{
    api::{Api, Failure, error, failure_response, json_response, parse_body},
    http::{Request, Response},
    screen,
    terminal::Input,
};
use crate::{
    caffeine::{Cup, Mode},
    pull_request::{Input as PrInput, Outcome as CheckOutcome, State as PrState, workspace_input},
    review::{Anchor, ReviewNote, Side, review_prompt},
    security::{Alerts, Last},
};
use gpui::App;
use herdr_client::{protocol::ClientKeyCode, scrollback::ScrollbackResponse};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    path::Path,
    time::{Duration, Instant},
};
use uuid::Uuid;

const MAX_DIFF_BYTES: usize = 128 * 1024;
const MAX_CLIPBOARD_BYTES: usize = 64 * 1024;
const MAX_REVIEW_NOTES: usize = 50;
const MAX_REVIEW_COMMENT: usize = 2000;
const MAX_SECURITY_ALERTS: usize = 100;

/// Requests crossing the `Backend` boundary into `AppBackend` / UI thread.
#[derive(Debug)]
pub(crate) enum Call {
    AppBell,
    AppBrowserOpen(Option<String>),
    AppFocus,
    AppState,
    AppTheme(String),
    CaffeineGet,
    CaffeineSet(Option<String>),
    CheckpointsDiff {
        from: String,
    },
    CheckpointsCreate {
        label: String,
    },
    CheckpointsList,
    ClaudeActivity {
        pane: Option<String>,
    },
    ClaudeSubAgents {
        panes: Vec<String>,
    },
    ClipboardGet,
    ClipboardSet(String),
    CloseAgent {
        host: Option<String>,
        pane_id: String,
    },
    CloseTab {
        host: Option<String>,
        tab_id: String,
    },
    Cost {
        refresh: bool,
    },
    DuplicateAgent {
        host: Option<String>,
        pane_id: String,
    },
    DuplicateTab {
        host: Option<String>,
        tab_id: String,
    },
    Gates,
    LessonsAdd {
        kind: String,
        text: String,
    },
    LessonsList,
    LessonsPin {
        number: usize,
        pinned: bool,
    },
    NotebookCreate {
        body: String,
        kind: String,
        title: String,
    },
    NotebookDelete {
        id: String,
    },
    NotebookList,
    NotebookToggle {
        field: String,
        id: String,
    },
    PrStack,
    ReviewFeedback {
        notes: Vec<FeedbackNote>,
    },
    SecurityAlerts,
    TerminalScrollback {
        before_row: Option<u32>,
        lines: u32,
    },
}

#[derive(Clone, Debug)]
pub(crate) struct FeedbackNote {
    pub(crate) code: String,
    pub(crate) comment: String,
    pub(crate) line: Option<u32>,
    pub(crate) path: String,
    pub(crate) side: Option<String>,
}

/// Non-blocking UI-thread operations triggered via `pump::Op::DevLoop`.
pub(super) enum Op {
    AppBell,
    AppBrowserOpen(Option<crate::browser::WebUrl>),
    AppFocus,
    AppSnapshot,
    Attachable,
    CaffeineGet,
    CaffeineSet(Option<Mode>),
    CheckoutInfo,
    ClipboardGet,
    ClipboardSet(String),
    CloseAgent {
        host: Option<String>,
        pane_id: String,
    },
    CloseTab {
        host: Option<String>,
        tab_id: String,
    },
    DuplicateAgent {
        host: Option<String>,
        pane_id: String,
    },
    DuplicateTab {
        host: Option<String>,
        tab_id: String,
    },
    PrStack,
    ScrollbackRead {
        before_row: Option<u32>,
        lines: u32,
    },
    SecurityAlerts,
    SendReviewFeedback(String),
}

pub(super) enum Answer {
    AppSnapshot(Box<pc::AppSnapshot>),
    Attachable(Option<super::pane_attach::Attachable>),
    CheckoutInfo {
        checkout: Option<PrInput>,
        company: String,
        repo_id: Option<Uuid>,
    },
    Json(Value),
    Scrollback(screen::ScrollbackPending),
}

/// Routes a `/api/...` request if it belongs to Phase-3 dev-loop features.
/// Returns `None` for any unknown path so `api.rs` falls through to `404`.
pub(super) fn route(api: &Api, request: &Request, now: Instant) -> Option<Response> {
    let is_get = request.method == super::http::Method::Get;
    let path = request.path.as_str();
    let call = match (path, is_get) {
        ("/api/app/state", true) => Call::AppState,
        ("/api/app/state", false) => return Some(error(405, "method", "Use GET")),
        ("/api/app/theme", false) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            let raw = parse_body(request)
                .and_then(|b| b.get("theme").and_then(Value::as_str).map(str::to_owned));
            let Some(name) = raw.as_deref().and_then(|v| pc::validate_theme_name(v).ok()) else {
                return Some(error(
                    400,
                    "bad_request",
                    "Send {\"theme\"} with a valid printable theme name",
                ));
            };
            Call::AppTheme(name)
        }
        ("/api/app/theme", true)
        | ("/api/app/bell", true)
        | ("/api/app/focus", true)
        | ("/api/app/browser/open", true) => {
            return Some(error(405, "method", "Use POST"));
        }
        ("/api/app/bell", false) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            Call::AppBell
        }
        ("/api/app/focus", false) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            Call::AppFocus
        }
        ("/api/app/browser/open", false) => {
            if let Err(denied) = api.terminal_gate(request, now) {
                return Some(denied);
            }
            let raw = parse_body(request)
                .and_then(|b| b.get("url").and_then(Value::as_str).map(str::to_owned))
                .filter(|s| !s.trim().is_empty());
            if let Some(ref url) = raw
                && let Err(msg) = pc::validate_browser_url(url)
            {
                return Some(error(400, "bad_request", msg));
            }
            Call::AppBrowserOpen(raw)
        }
        ("/api/tabs/close", false) | ("/api/tabs/duplicate", false) => {
            if let Err(denied) = api.terminal_gate(request, now) {
                return Some(denied);
            }
            let (tab_id, host) = match parse_target_id(request, "tab_id") {
                Ok(parsed) => parsed,
                Err(resp) => return Some(resp),
            };
            if path == "/api/tabs/close" {
                Call::CloseTab { host, tab_id }
            } else {
                Call::DuplicateTab { host, tab_id }
            }
        }
        ("/api/agents/close", false) | ("/api/agents/duplicate", false) => {
            if let Err(denied) = api.terminal_gate(request, now) {
                return Some(denied);
            }
            let (pane_id, host) = match parse_target_id(request, "pane_id") {
                Ok(parsed) => parsed,
                Err(resp) => return Some(resp),
            };
            if path == "/api/agents/close" {
                Call::CloseAgent { host, pane_id }
            } else {
                Call::DuplicateAgent { host, pane_id }
            }
        }
        ("/api/caffeine", true) => Call::CaffeineGet,
        ("/api/caffeine", false) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            let mode = parse_body(request)
                .and_then(|b| b.get("mode").and_then(Value::as_str).map(str::to_owned));
            Call::CaffeineSet(mode)
        }
        ("/api/claude/activity", true) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            Call::ClaudeActivity { pane: None }
        }
        ("/api/claude/activity", false) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            let pane = parse_body(request)
                .and_then(|b| b.get("pane").and_then(Value::as_str).map(str::to_owned))
                .filter(|s| !s.is_empty());
            Call::ClaudeActivity { pane }
        }
        ("/api/claude/sub_agents", false) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            let Some(panes) = parse_body(request).as_ref().and_then(sub_agents::panes) else {
                return Some(error(400, "bad_request", "Send {\"panes\": [..]}"));
            };
            Call::ClaudeSubAgents { panes }
        }
        ("/api/clipboard", true) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            Call::ClipboardGet
        }
        ("/api/clipboard", false) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            let Some(text) = parse_body(request)
                .and_then(|b| b.get("text").and_then(Value::as_str).map(str::to_owned))
            else {
                return Some(error(400, "bad_request", "Send {\"text\"}"));
            };
            // The text is bounded by the body cap, `http::MAX_BODY` (8 KiB):
            // a larger request is refused with 413 before it reaches here.
            Call::ClipboardSet(text)
        }
        ("/api/cost", true) => Call::Cost { refresh: false },
        ("/api/cost/refresh", false) => Call::Cost { refresh: true },
        ("/api/checkpoints", true) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            Call::CheckpointsList
        }
        ("/api/checkpoints", false) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            let label = parse_body(request)
                .and_then(|b| b.get("label").and_then(Value::as_str).map(str::to_owned))
                .unwrap_or_else(|| "Phone checkpoint".to_owned());
            Call::CheckpointsCreate { label }
        }
        ("/api/checkpoints/diff", false) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            let Some(from) = parse_body(request)
                .and_then(|b| b.get("from").and_then(Value::as_str).map(str::to_owned))
                .filter(|s| !s.is_empty())
            else {
                return Some(error(400, "bad_request", "Send {\"from\"}"));
            };
            Call::CheckpointsDiff { from }
        }
        ("/api/pr/stack", true) => Call::PrStack,
        ("/api/notebook", true) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            Call::NotebookList
        }
        ("/api/notebook", false) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            let Some(body) = parse_body(request) else {
                return Some(error(400, "bad_request", "Expected JSON body"));
            };
            let kind = body
                .get("kind")
                .and_then(Value::as_str)
                .unwrap_or("note")
                .to_owned();
            let title = body
                .get("title")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned();
            let text = body
                .get("body")
                .and_then(Value::as_str)
                .unwrap_or("")
                .to_owned();
            if title.is_empty() && text.trim().is_empty() {
                return Some(error(400, "bad_request", "Provide a title or body"));
            }
            Call::NotebookCreate {
                body: text,
                kind,
                title,
            }
        }
        ("/api/notebook/toggle", false) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            let Some((id, field)) = parse_body(request).and_then(|b| {
                Some((
                    b.get("id")?.as_str()?.to_owned(),
                    b.get("field")
                        .and_then(Value::as_str)
                        .unwrap_or("done")
                        .to_owned(),
                ))
            }) else {
                return Some(error(400, "bad_request", "Send {\"id\", \"field\"}"));
            };
            Call::NotebookToggle { field, id }
        }
        ("/api/notebook/delete", false) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            let Some(id) = parse_body(request)
                .and_then(|b| b.get("id").and_then(Value::as_str).map(str::to_owned))
            else {
                return Some(error(400, "bad_request", "Send {\"id\"}"));
            };
            Call::NotebookDelete { id }
        }
        ("/api/lessons", true) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            Call::LessonsList
        }
        ("/api/lessons", false) => {
            if let Err(denied) = api.secret_gate(request, now) {
                return Some(denied);
            }
            let Some(body) = parse_body(request) else {
                return Some(error(400, "bad_request", "Expected JSON body"));
            };
            if let Some(number) = body.get("number").and_then(Value::as_u64) {
                let pinned = body.get("pinned").and_then(Value::as_bool).unwrap_or(true);
                Call::LessonsPin {
                    number: usize::try_from(number).unwrap_or(usize::MAX),
                    pinned,
                }
            } else if let Some(text) = body.get("text").and_then(Value::as_str) {
                let kind = body
                    .get("kind")
                    .and_then(Value::as_str)
                    .unwrap_or("fact")
                    .to_owned();
                Call::LessonsAdd {
                    kind,
                    text: text.to_owned(),
                }
            } else {
                return Some(error(
                    400,
                    "bad_request",
                    "Send {\"text\", \"kind\"} or {\"number\", \"pinned\"}",
                ));
            }
        }
        ("/api/security", true) => Call::SecurityAlerts,
        ("/api/gates", true) => Call::Gates,
        ("/api/review/feedback", false) => {
            if let Err(denied) = api.terminal_gate(request, now) {
                return Some(denied);
            }
            let Some(notes) = parse_body(request).as_ref().and_then(parse_feedback_notes) else {
                return Some(error(
                    400,
                    "bad_request",
                    "Send 1..=50 review notes with valid relative paths and comments",
                ));
            };
            Call::ReviewFeedback { notes }
        }
        ("/api/terminal/scrollback", false) => {
            if let Err(denied) = api.terminal_gate(request, now) {
                return Some(denied);
            }
            let body = parse_body(request);
            let before_row = body
                .as_ref()
                .and_then(|b| b.get("before_row"))
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok());
            let lines = body
                .as_ref()
                .and_then(|b| b.get("lines"))
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(250)
                .clamp(1, 400);
            Call::TerminalScrollback { before_row, lines }
        }
        ("/api/cost" | "/api/pr/stack" | "/api/security" | "/api/gates", false) => {
            return Some(error(405, "method", "Use GET"));
        }
        (
            "/api/cost/refresh"
            | "/api/claude/sub_agents"
            | "/api/checkpoints/diff"
            | "/api/notebook/toggle"
            | "/api/notebook/delete"
            | "/api/review/feedback"
            | "/api/terminal/scrollback"
            | "/api/tabs/close"
            | "/api/tabs/duplicate"
            | "/api/agents/close"
            | "/api/agents/duplicate",
            true,
        ) => return Some(error(405, "method", "Use POST")),
        _ => return None,
    };

    Some(match api.backend().devloop(call) {
        Ok(value) => json_response(200, &value),
        Err(failure) => failure_response(failure),
    })
}

fn parse_target_id(request: &Request, field: &str) -> Result<(String, Option<String>), Response> {
    let body = parse_body(request)
        .ok_or_else(|| error(400, "bad_request", "Send a JSON object with the target id"))?;
    let id = body
        .get(field)
        .and_then(super::api::bounded_id)
        .ok_or_else(|| error(400, "bad_request", "Missing or invalid target id"))?;
    let host = match body.get("host_id") {
        None | Some(Value::Null) => None,
        Some(value) => Some(
            super::api::bounded_id(value)
                .ok_or_else(|| error(400, "bad_request", "host_id must be a short id"))?,
        ),
    };
    Ok((id, host))
}

fn valid_rel_path(path: &str) -> bool {
    !path.is_empty()
        && path.len() <= 512
        && !path.starts_with('/')
        && !path.chars().any(char::is_control)
        && !Path::new(path).components().any(|c| {
            matches!(
                c,
                std::path::Component::ParentDir | std::path::Component::RootDir
            )
        })
}

fn parse_feedback_notes(body: &Value) -> Option<Vec<FeedbackNote>> {
    let arr = body.get("notes")?.as_array()?;
    if arr.is_empty() || arr.len() > MAX_REVIEW_NOTES {
        return None;
    }
    let mut notes = Vec::with_capacity(arr.len());
    for entry in arr {
        let path = entry.get("path")?.as_str()?;
        if !valid_rel_path(path) {
            return None;
        }
        let comment = entry.get("comment")?.as_str()?.trim();
        if comment.is_empty() || comment.chars().count() > MAX_REVIEW_COMMENT {
            return None;
        }
        let line = entry
            .get("line")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok());
        let side = entry.get("side").and_then(Value::as_str).map(str::to_owned);
        let code = entry
            .get("code")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        notes.push(FeedbackNote {
            code,
            comment: comment.to_owned(),
            line,
            path: path.to_owned(),
            side,
        });
    }
    Some(notes)
}

/// Runs UI-thread-only operations from `AppBackend::devloop`. Never blocks.
pub(super) fn run_ui(op: Op, cx: &mut App) -> Result<Answer, Failure> {
    match op {
        Op::AppBell => pc::ring_bell(cx).map(Answer::Json),
        Op::AppBrowserOpen(url) => pc::open_browser_tab(cx, url).map(Answer::Json),
        Op::AppFocus => pc::focus_window(cx).map(Answer::Json),
        Op::AppSnapshot => pc::snapshot(cx).map(|s| Answer::AppSnapshot(Box::new(s))),
        Op::Attachable => Ok(Answer::Attachable(screen::attachable(cx))),
        Op::CaffeineGet => Ok(Answer::Json(caffeine_json(crate::caffeine::cup(cx)))),
        Op::CaffeineSet(mode) => {
            crate::caffeine::set_mode(cx, mode, |err, _| {
                tracing::warn!(%err, "Phone caffeine request failed");
            });
            Ok(Answer::Json(caffeine_json(crate::caffeine::cup(cx))))
        }
        Op::CheckoutInfo => Ok(checkout_info(cx)),
        Op::ClipboardGet => {
            let raw = cx
                .read_from_clipboard()
                .and_then(|item| item.text())
                .unwrap_or_default();
            let truncated = raw.len() > MAX_CLIPBOARD_BYTES;
            let text = if truncated {
                let mut end = MAX_CLIPBOARD_BYTES;
                while end > 0 && !raw.is_char_boundary(end) {
                    end -= 1;
                }
                raw[..end].to_owned()
            } else {
                raw
            };
            Ok(Answer::Json(json!({
                "text": text,
                "truncated": truncated,
            })))
        }
        Op::ClipboardSet(text) => {
            let bytes = text.len();
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
            Ok(Answer::Json(json!({ "ok": true, "bytes": bytes })))
        }
        Op::CloseAgent { host, pane_id } => {
            super::desk::close_pane_on(cx, &pane_id, host.as_deref()).map(Answer::Json)
        }
        Op::CloseTab { host, tab_id } => {
            super::desk::close_tab_on(cx, &tab_id, host.as_deref()).map(Answer::Json)
        }
        Op::DuplicateAgent { host, pane_id } => {
            super::desk::duplicate_pane_on(cx, &pane_id, host.as_deref()).map(Answer::Json)
        }
        Op::DuplicateTab { host, tab_id } => {
            super::desk::duplicate_tab_on(cx, &tab_id, host.as_deref()).map(Answer::Json)
        }
        Op::PrStack => Ok(Answer::Json(pr_stack_json(cx))),
        Op::ScrollbackRead { before_row, lines } => Ok(Answer::Scrollback(
            screen::queue_scrollback_read(cx, before_row, lines)?,
        )),
        Op::SecurityAlerts => Ok(Answer::Json(security_json(cx))),
        Op::SendReviewFeedback(prompt) => {
            screen::type_in(cx, [Input::Text(prompt)])?;
            screen::type_in(
                cx,
                [Input::Key {
                    code: ClientKeyCode::Enter,
                    control: false,
                }],
            )?;
            Ok(Answer::Json(json!({ "sent": true })))
        }
    }
}

/// Executes a `Call` on the HTTP worker thread, calling back into UI only via `ui_call`.
pub(super) fn execute(
    call: Call,
    ui_call: &dyn Fn(Op) -> Result<Answer, Failure>,
) -> Result<Value, Failure> {
    match call {
        Call::AppBell => expect_json(ui_call(Op::AppBell)?),
        Call::AppBrowserOpen(raw) => {
            let url = match raw {
                Some(raw) => Some(
                    pc::validate_browser_url(&raw)
                        .map_err(|msg| Failure::Refused(msg.to_owned()))?,
                ),
                None => None,
            };
            expect_json(ui_call(Op::AppBrowserOpen(url))?)
        }
        Call::AppFocus => expect_json(ui_call(Op::AppFocus)?),
        Call::CloseAgent { host, pane_id } => {
            expect_json(ui_call(Op::CloseAgent { host, pane_id })?)
        }
        Call::CloseTab { host, tab_id } => expect_json(ui_call(Op::CloseTab { host, tab_id })?),
        Call::DuplicateAgent { host, pane_id } => {
            expect_json(ui_call(Op::DuplicateAgent { host, pane_id })?)
        }
        Call::DuplicateTab { host, tab_id } => {
            expect_json(ui_call(Op::DuplicateTab { host, tab_id })?)
        }
        Call::AppState => {
            let Answer::AppSnapshot(snap) = ui_call(Op::AppSnapshot)? else {
                return Err(Failure::Unavailable);
            };
            Ok(pc::state_json(*snap))
        }
        Call::AppTheme(name) => {
            let Answer::AppSnapshot(snap) = ui_call(Op::AppSnapshot)? else {
                return Err(Failure::Unavailable);
            };
            pc::apply_theme(snap.config, &name)
        }
        Call::CaffeineGet => expect_json(ui_call(Op::CaffeineGet)?),
        Call::CaffeineSet(mode) => {
            let parsed = match mode.as_deref() {
                None | Some("off") => None,
                Some("indefinite" | "on") => Some(Mode::Indefinite),
                Some("until_agents_finish" | "agents") => Some(Mode::UntilAgentsFinish),
                Some(other) => {
                    return Err(Failure::Refused(format!("Unknown caffeine mode: {other}")));
                }
            };
            expect_json(ui_call(Op::CaffeineSet(parsed))?)
        }
        Call::PrStack => expect_json(ui_call(Op::PrStack)?),
        Call::TerminalScrollback { before_row, lines } => {
            let Answer::Scrollback(pending) = ui_call(Op::ScrollbackRead { before_row, lines })?
            else {
                return Err(Failure::Unavailable);
            };
            match pending {
                screen::ScrollbackPending::Immediate(v) => Ok(v),
                screen::ScrollbackPending::Pending {
                    end_row,
                    inbox,
                    pane_id,
                    request_id,
                    start_row,
                } => wait_scrollback(inbox, &request_id, &pane_id, start_row, end_row),
            }
        }
        Call::ClipboardGet => expect_json(ui_call(Op::ClipboardGet)?),
        Call::ClipboardSet(text) => expect_json(ui_call(Op::ClipboardSet(text))?),
        Call::SecurityAlerts => expect_json(ui_call(Op::SecurityAlerts)?),
        Call::ReviewFeedback { notes } => {
            let Answer::CheckoutInfo { checkout, .. } = ui_call(Op::CheckoutInfo)? else {
                return Err(Failure::Unavailable);
            };
            let checkout_label = checkout
                .as_ref()
                .and_then(|c| c.checkout.as_deref())
                .unwrap_or("focused checkout");
            let built: Vec<ReviewNote> = notes
                .into_iter()
                .filter_map(|note| {
                    let anchor = match note.line {
                        Some(number) => Anchor::Line {
                            path: note.path,
                            side: match note.side.as_deref() {
                                Some("removed") => Side::Removed,
                                Some("added") => Side::Added,
                                _ => Side::Unchanged,
                            },
                            number,
                            code: note.code,
                            before: None,
                        },
                        None => Anchor::File { path: note.path },
                    };
                    ReviewNote::new(anchor, &note.comment)
                })
                .collect();
            if built.is_empty() {
                return Err(Failure::Refused("No non-empty review notes".to_owned()));
            }
            let prompt = review_prompt(checkout_label, &built);
            expect_json(ui_call(Op::SendReviewFeedback(prompt))?)
        }
        other => read::execute(other, ui_call),
    }
}

fn expect_json(answer: Answer) -> Result<Value, Failure> {
    match answer {
        Answer::Json(v) => Ok(v),
        _ => Err(Failure::Unavailable),
    }
}

fn wait_scrollback(
    inbox: std::sync::Arc<std::sync::Mutex<crate::scrollback::Inbox>>,
    request_id: &str,
    pane_id: &str,
    start_row: u32,
    end_row: u32,
) -> Result<Value, Failure> {
    for _ in 0..75 {
        let answer = inbox
            .lock()
            .ok()
            .and_then(|mut guard| guard.take(request_id));
        match answer {
            Some(Ok(ScrollbackResponse::PaneSelection(sel))) => {
                let raw = sel.text;
                let mut lines: Vec<&str> = raw.split('\n').collect();
                if raw.ends_with('\n') && lines.last() == Some(&"") {
                    lines.pop();
                }
                let mut total_bytes = 0usize;
                let mut bounded = Vec::with_capacity(lines.len().min(400));
                for line in lines.into_iter().take(400) {
                    total_bytes += line.len();
                    if total_bytes > MAX_DIFF_BYTES {
                        break;
                    }
                    bounded.push(line);
                }
                return Ok(json!({
                    "supported": true,
                    "pane_id": pane_id,
                    "start_row": start_row,
                    "end_row": end_row,
                    "has_more": start_row > 0,
                    "lines": bounded,
                }));
            }
            Some(_) => {
                return Ok(json!({
                    "supported": true,
                    "pane_id": pane_id,
                    "start_row": end_row,
                    "end_row": end_row,
                    "has_more": false,
                    "lines": [],
                }));
            }
            None => std::thread::sleep(Duration::from_millis(8)),
        }
    }
    if let Ok(mut guard) = inbox.lock() {
        guard.discard(request_id);
    }
    Ok(json!({
        "supported": true,
        "pane_id": pane_id,
        "start_row": end_row,
        "end_row": end_row,
        "has_more": false,
        "lines": [],
    }))
}

fn caffeine_json(cup: Cup) -> Value {
    let state = match cup {
        Cup::Off => "off",
        Cup::Pending => "pending",
        Cup::On(Mode::Indefinite) => "indefinite",
        Cup::On(Mode::UntilAgentsFinish) => "until_agents_finish",
    };
    json!({ "state": state })
}

fn checkout_info(cx: &App) -> Answer {
    let checkout = screen::checkout(cx);
    let repo_id = checkout
        .as_ref()
        .and_then(|input| input.repo_key.as_deref())
        .and_then(|key| crate::ledger::repository_id(&crate::usage::Host::Local, key));
    let company = crate::company::active(cx).slug.clone();
    Answer::CheckoutInfo {
        checkout,
        company,
        repo_id,
    }
}

fn pr_stack_json(cx: &App) -> Value {
    let items = screen::with_frontmost(cx, |view| {
        let Some(_) = view.pr_profile() else {
            return Vec::new();
        };
        let Some(origin) = view.pr_origin() else {
            return Vec::new();
        };
        let Some(snapshot) = view.live.snapshot.as_ref() else {
            return Vec::new();
        };
        let mut raw = Vec::new();
        let mut by_branch: HashMap<String, u64> = HashMap::new();
        for workspace in &snapshot.workspaces {
            let Ok(input) = workspace_input(workspace, &origin) else {
                continue;
            };
            let Some(pr) = view.menu.pr_cache.get(&input) else {
                continue;
            };
            by_branch.insert(pr.head_ref_name.clone(), pr.number);
            raw.push((workspace.workspace_id.clone(), workspace.label.clone(), pr));
        }
        raw.into_iter()
            .map(|(workspace_id, workspace_name, pr)| {
                let mut passed = 0u64;
                let mut failed = 0u64;
                let mut pending = 0u64;
                for (_, outcome, _) in pr.check_details() {
                    match outcome {
                        CheckOutcome::Passed => passed += 1,
                        CheckOutcome::Failed => failed += 1,
                        CheckOutcome::Pending => pending += 1,
                        CheckOutcome::Skipped => {}
                    }
                }
                let state = match pr.state {
                    PrState::Open if pr.is_draft => "draft",
                    PrState::Open => "open",
                    PrState::Merged => "merged",
                    PrState::Closed => "closed",
                    PrState::Unknown => "unknown",
                };
                let parent_number = by_branch.get(&pr.base_ref_name).copied();
                json!({
                    "workspace_id": workspace_id,
                    "workspace_name": workspace_name,
                    "number": pr.number,
                    "title": pr.title,
                    "state": state,
                    "branch": pr.head_ref_name,
                    "base_branch": pr.base_ref_name,
                    "parent_number": parent_number,
                    "review_decision": format!("{:?}", pr.review_decision),
                    "merge_state": format!("{:?}", pr.merge_state_status),
                    "checks_passed": passed,
                    "checks_failed": failed,
                    "checks_pending": pending,
                    "url": pr.url,
                })
            })
            .collect::<Vec<_>>()
    })
    .unwrap_or_default();
    json!({ "items": items })
}

fn security_json(cx: &App) -> Value {
    let Some(last) = cx.try_global::<Last>() else {
        return json!({ "read_at": null, "repositories": [] });
    };
    let mut remaining = MAX_SECURITY_ALERTS;
    let repos: Vec<Value> = last
        .repos
        .iter()
        .map(|repo| {
            let (state, total, error) = match &repo.alerts {
                Ok(Alerts::Open { total, .. }) => ("open", *total, None),
                Ok(Alerts::Off) => ("off", 0, None),
                Ok(Alerts::Hidden) => ("hidden", 0, None),
                Err(err) => ("failed", 0, Some(err.to_string())),
            };
            let take_here = repo.open().len().min(remaining);
            remaining -= take_here;
            let alerts: Vec<Value> = repo
                .open()
                .iter()
                .take(take_here)
                .map(|alert| {
                    json!({
                        "number": alert.number,
                        "severity": format!("{:?}", alert.severity).to_ascii_lowercase(),
                        "package": alert.package,
                        "summary": alert.summary,
                        "url": format!("{}/{}", repo.alerts_url(), alert.number),
                    })
                })
                .collect();
            json!({
                "name": repo.name,
                "url": repo.alerts_url(),
                "state": state,
                "total": total,
                "error": error,
                "alerts": alerts,
            })
        })
        .collect();
    json!({
        "read_at": last.read_at.map(|at| at.to_rfc3339()),
        "repositories": repos,
    })
}
