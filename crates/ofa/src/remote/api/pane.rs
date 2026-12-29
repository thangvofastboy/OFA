//! The calls that read or drive the focused terminal. Each is judged by
//! [`Api::terminal_gate`] first, as a phone holding a token can type into a shell.

use super::{
    Api, Instant, Method, Request, Response, Value, bounded_id, error, failure_response,
    json_response, pane_only, parse_body, screen_body,
};
use crate::{
    controls::Command,
    navigation::NavigationTarget,
    remote::{
        desk,
        pane_attach::Size,
        screen::MAX_PANE_ID,
        tab_rename::{self, Renamed},
        terminal,
    },
};
use serde_json::json;
use std::time::{SystemTime, UNIX_EPOCH};

/// The most lines one scroll request moves: enough to reach the top of a long
/// history in one go, within the u16 a wheel event carries.
const MAX_SCROLL: i64 = 5_000;
/// A click's limits: the rows the phone keeps, and a row's text, which is a
/// few hundred cells at most.
const MAX_CLICK_ROWS: u64 = 500;
const MAX_CLICK_OFFSET: u64 = 4_096;
const MAX_CLICK_TEXT: usize = 4_096;
/// The longest screen revision a click may name; a real one is far shorter.
const MAX_CLICK_REVISION: usize = 256;

/// Parses an optional `host_id` field (`None` if missing or `null`, error if present and invalid).
pub(in crate::remote) fn optional_host_id(body: &Value) -> Result<Option<String>, Response> {
    match body.get("host_id") {
        None | Some(Value::Null) => Ok(None),
        Some(value) => match bounded_id(value) {
            Some(id) => Ok(Some(id)),
            None => Err(error(400, "bad_request", "host_id must be a short id")),
        },
    }
}

/// Whether `pane`, taken from a path, is a pane id as Herdr makes them.
pub(in crate::remote) fn herdr_pane_id(pane: &str) -> bool {
    let id_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.');
    !pane.is_empty() && pane.len() <= MAX_PANE_ID && pane.chars().all(id_char)
}

impl Api {
    /// What the agent in `pane` last said, for the phone to read aloud. It is
    /// the conversation, so it is as private as the terminal and judged by the
    /// same gate. The pane is part of the path, as a query is not kept.
    pub(super) fn last_reply(&self, request: &Request, pane: &str, now: Instant) -> Response {
        if request.method != Method::Get {
            return error(405, "method", "Use GET");
        }
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        if !herdr_pane_id(pane) {
            return error(400, "bad_request", "The pane id is not one Herdr makes");
        }
        match self.backend.last_reply(pane) {
            Ok(Some(reply)) => json_response(
                200,
                &json!({
                    "pane_id": pane,
                    "id": reply.id,
                    "text": reply.text,
                    "truncated": reply.truncated,
                    "timestamp": reply.timestamp,
                    // The computer's clock, so the phone can tell a reply
                    // written after a turn began from the one before it.
                    "server_time_ms": SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .ok()
                        .and_then(|since| u64::try_from(since.as_millis()).ok())
                        .unwrap_or(0),
                }),
            ),
            Ok(None) => error(404, "no_reply", "The agent has no reply to read"),
            Err(failure) => failure_response(failure),
        }
    }

    /// Structured chat history for a Claude Code agent pane, guarded by `terminal_gate`.
    pub(super) fn agent_chat(&self, request: &Request, pane: &str, now: Instant) -> Response {
        if request.method != Method::Get {
            return error(405, "method", "Use GET");
        }
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let id_char = |c: char| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.');
        if pane.is_empty() || pane.len() > MAX_PANE_ID || !pane.chars().all(id_char) {
            return error(400, "bad_request", "The pane id is not one Herdr makes");
        }
        match self.backend.chat(pane) {
            Ok(Some(feed)) => {
                if request.header("x-ofa-chat-rev") == Some(feed.revision.as_str()) {
                    json_response(
                        200,
                        &json!({ "unchanged": true, "revision": feed.revision }),
                    )
                } else {
                    json_response(200, &feed.to_json())
                }
            }
            Ok(None) => error(404, "no_chat", "No chat transcript for this pane"),
            Err(failure) => failure_response(failure),
        }
    }

    pub(super) fn screen(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        // A phone that names its grid gets the pane at that size, when the
        // window reaches its daemon on this machine.
        if let Some(size) = request.header("x-ofa-size").and_then(Size::parse)
            && let Some(attachable) = self.backend.attachable()
        {
            return match self
                .attaches
                .serve(attachable, size, request.header("x-ofa-cursor"))
            {
                Ok(value) => json_response(200, &value),
                Err(failure) => failure_response(failure),
            };
        }
        match self
            .backend
            .screen(request.header("x-ofa-screen"), pane_only(request))
        {
            Ok(None) => json_response(200, &json!({ "unchanged": true })),
            Ok(Some(screen)) => json_response(200, &screen_body(&screen)),
            Err(failure) => failure_response(failure),
        }
    }

    pub(super) fn type_in(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let Some(body) = parse_body(request) else {
            return error(400, "bad_request", "Send {\"text\"} or {\"key\"}");
        };
        // A batch's refusals carry their own code: an older OFA answers a batch
        // with `bad_request`, which tells a phone to send one input at a time.
        let inputs = if body.get("inputs").is_some() {
            match terminal::parse_inputs(&body) {
                Ok(inputs) => inputs,
                Err(refusal) => return error(400, "bad_inputs", &refusal.to_string()),
            }
        } else {
            match terminal::parse_input(&body) {
                Ok(input) => vec![input],
                Err(message) => return error(400, "bad_request", message),
            }
        };
        let pane = match body.get("pane_id") {
            None => None,
            Some(id) => match bounded_id(id) {
                Some(id) => Some(id),
                None => return error(400, "bad_request", "pane_id must be a short id"),
            },
        };
        let host = match optional_host_id(&body) {
            Ok(host) => host,
            Err(response) => return response,
        };
        let mut answer = Value::Null;
        // A phone's Claude command between its words and Enter finishes first.
        let _typing = self.claude_previews.typing();
        for (index, (wait, message)) in terminal::messages(inputs).into_iter().enumerate() {
            // The HTTP connection's own thread, never the UI thread.
            std::thread::sleep(wait);
            match self
                .backend
                .type_all_on(message, pane.clone(), host.as_deref())
            {
                Ok(value) => answer = value,
                // Part is in the pane: never a 4xx, which tells a phone nothing was typed.
                Err(_) if index > 0 => {
                    return error(500, "partly_typed", "Only part of the input was typed");
                }
                Err(failure) => return failure_response(failure),
            }
        }
        self.note_input(now);
        json_response(200, &answer)
    }

    /// Moves the computer's focus to a workspace, tab or agent pane. It changes
    /// what the desktop shows, as typing changes what runs, so the terminal
    /// gate applies.
    pub(super) fn focus(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let Some(body) = parse_body(request) else {
            return error(
                400,
                "bad_request",
                "Send one of {\"workspace_id\"}, {\"tab_id\"}, {\"pane_id\"}",
            );
        };
        let id = |key: &str| body.get(key).and_then(bounded_id);
        let target = match (id("workspace_id"), id("tab_id"), id("pane_id")) {
            (Some(id), None, None) => Some(NavigationTarget::Workspace(id)),
            (None, Some(id), None) => Some(NavigationTarget::Tab(id)),
            (None, None, Some(id)) => Some(NavigationTarget::Pane(id)),
            _ => None,
        };
        let Some(target) = target else {
            return error(
                400,
                "bad_request",
                "Send one of {\"workspace_id\"}, {\"tab_id\"}, {\"pane_id\"}",
            );
        };
        let host = match optional_host_id(&body) {
            Ok(host) => host,
            Err(response) => return response,
        };
        match self.backend.focus_on(target, host.as_deref()) {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }

    /// Renames a tab. It changes what the computer's tab strip shows, so it is
    /// as private as focusing or typing: the terminal's gate, not only a token.
    pub(super) fn rename_tab(&self, request: &Request, now: Instant) -> Response {
        self.rename(request, now, Renamed::Tab)
    }

    /// Renames a pane or a workspace, behind the same gate and bounds as a tab.
    pub(super) fn rename(&self, request: &Request, now: Instant, what: Renamed) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let key = what.key();
        let Some(body) = parse_body(request) else {
            return error(400, "bad_request", &format!("Send {{\"{key}\", \"name\"}}"));
        };
        let Some(id) = body.get(key).and_then(bounded_id) else {
            return error(400, "bad_request", &format!("{key} must be a short id"));
        };
        let name = match tab_rename::name(body.get("name")) {
            Ok(name) => name,
            Err(refusal) => return error(400, "bad_request", &refusal.to_string()),
        };
        let host = match optional_host_id(&body) {
            Ok(host) => host,
            Err(response) => return response,
        };
        let renamed = match what {
            Renamed::Tab => self.backend.rename_tab_on(&id, &name, host.as_deref()),
            Renamed::Pane | Renamed::Workspace => {
                self.backend.rename_on(what, &id, &name, host.as_deref())
            }
        };
        match renamed {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }

    /// Opens a workspace, tab or split on the computer, as its shortcut would.
    /// `command = "tab"` also accepts an optional `name` (checked like a rename).
    pub(super) fn create(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let Some(body) = parse_body(request) else {
            return error(
                400,
                "bad_request",
                "Send {\"command\"}: workspace, tab, split_right, split_down, next_tab or previous_tab",
            );
        };
        let Some(command) = body
            .get("command")
            .and_then(Value::as_str)
            .and_then(desk::command)
        else {
            return error(
                400,
                "bad_request",
                "Send {\"command\"}: workspace, tab, split_right, split_down, next_tab or previous_tab",
            );
        };
        if self.waiting_for_login() && !desk::runs_before_login(command) {
            return super::waiting_for_login();
        }
        let name = match body.get("name") {
            None | Some(Value::Null) => None,
            Some(value) if command == Command::Tab => match tab_rename::name(Some(value)) {
                Ok(name) => Some(name),
                Err(refusal) => return error(400, "bad_request", &refusal.to_string()),
            },
            Some(_) => {
                return error(
                    400,
                    "bad_request",
                    "name is only valid with command \"tab\"",
                );
            }
        };
        let result = if command == Command::Tab {
            self.backend.create_tab(name.as_deref())
        } else {
            self.backend.run(command)
        };
        match result {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }

    pub(super) fn scroll(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let lines = parse_body(request)
            .and_then(|body| body.get("lines").and_then(Value::as_i64))
            .filter(|lines| *lines != 0 && lines.abs() <= MAX_SCROLL)
            .and_then(|lines| i16::try_from(lines).ok());
        let Some(lines) = lines else {
            return error(
                400,
                "bad_request",
                "Send {\"lines\"}: 1 to 5000, negative to scroll down",
            );
        };
        match self.backend.scroll(lines) {
            Ok(value) => {
                self.note_input(now);
                json_response(200, &value)
            }
            Err(failure) => failure_response(failure),
        }
    }

    /// Clicks where the phone tapped, as the computer's mouse would. A click
    /// is input into a pane, so the terminal gate applies.
    pub(super) fn click(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let tap = parse_body(request).and_then(|body| {
            let row = body.get("row").and_then(Value::as_u64)?;
            let offset = body.get("offset").and_then(Value::as_u64)?;
            let text = body.get("text").and_then(Value::as_str)?;
            let revision = body.get("revision").and_then(Value::as_str)?;
            if row >= MAX_CLICK_ROWS
                || offset > MAX_CLICK_OFFSET
                || text.len() > MAX_CLICK_TEXT
                || revision.len() > MAX_CLICK_REVISION
            {
                return None;
            }
            Some((
                u16::try_from(row).ok()?,
                u32::try_from(offset).ok()?,
                text.to_owned(),
                revision.to_owned(),
            ))
        });
        let Some((row, offset, text, revision)) = tap else {
            return error(
                400,
                "bad_request",
                "Send {\"row\", \"offset\", \"text\", \"revision\"}: row below 500, offset to 4096",
            );
        };
        match self
            .backend
            .click(row, offset, &text, &revision, pane_only(request))
        {
            Ok(value) => {
                self.note_input(now);
                json_response(200, &value)
            }
            Err(failure) => failure_response(failure),
        }
    }
}
