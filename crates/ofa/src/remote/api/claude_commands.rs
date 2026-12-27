//! The phone's claude-swap, /mods and /tutien commands (`crate::claude_commands`).
//!
//! `GET /api/claude/commands` lists the catalog the phone may send. `POST
//! /api/claude/commands/preview` renders a row and checks its pane, and hands
//! back the exact text with a single-use token; `POST /api/claude/commands/send`
//! types that text, waits, checks the pane again and presses Enter. The token
//! keeps the text the phone confirmed from changing, and lets a double tap
//! type it only once. Every route is behind [`Api::terminal_gate`], as typing
//! into Claude is as weighty as typing into its shell.
use super::{
    Api, Failure, Instant, Method, PoisonError, Request, Response, Value, bounded_id, error,
    failure_response, json_response, optional_host_id, parse_body,
    route_spec::{PreLogin, RouteSpec},
};
use crate::{
    agent_notes::SUBMIT_DELAY,
    claude_commands::{self as catalog, Danger, Refusal, Row, SlotKind, Surface},
    i18n::vietnamese_of,
};
use serde_json::json;
use std::{collections::VecDeque, sync::Mutex, time::Duration};

const CATALOG_PATH: &str = "/api/claude/commands";
const PREVIEW_PATH: &str = "/api/claude/commands/preview";
const SEND_PATH: &str = "/api/claude/commands/send";
/// The catalog is a read; a preview reads the pane and a send types into it,
/// so both wait for login and an approved device.
pub(super) const ROUTES: &[RouteSpec] = &[
    RouteSpec::get(CATALOG_PATH).before_login(PreLogin::Allow),
    RouteSpec::post(PREVIEW_PATH),
    RouteSpec::post(SEND_PATH),
];
/// Previews kept at once; a new one past this drops the oldest.
const MAX_PENDING: usize = 32;
/// How long a preview's token may be sent.
const TOKEN_LIFE: Duration = Duration::from_secs(60);
/// 128 random bits, as hex.
const TOKEN_HEX: usize = 32;
const MAX_ROW_ID: usize = 64;
/// More slots than any row has, and a value longer than any slot takes, in
/// characters as the catalog counts them.
const MAX_SLOTS: usize = 8;
const MAX_SLOT_VALUE: usize = 256;

/// One step of typing a command into a Claude pane, as the app takes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ClaudeCall {
    /// Checks `pane` on `host` (or whichever host holds it) and names it.
    /// A command to confirm never settles a repeated pane id by the
    /// selected host.
    Pane {
        danger: Danger,
        host: Option<String>,
        idle_only: bool,
        pane: String,
    },
    /// Checks `pane` on `host` again and types `text` there, without Enter,
    /// only while the daemon is the boot the preview saw and the pane is in
    /// the same tab: Herdr reuses pane ids such as `p1` after a restart.
    Words {
        boot_id: String,
        host: String,
        idle_only: bool,
        pane: String,
        tab_id: String,
        text: String,
    },
    /// Checks the pane `Words` typed into once more, on the same host and
    /// daemon boot, and presses Enter.
    Enter {
        idle_only: bool,
        pane: String,
        typed: Typed,
    },
}

/// The app's answer to a [`ClaudeCall`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ClaudeAnswer {
    Entered,
    Pane(ClaudePane),
    Typed(Typed),
}

/// Where a preview's command would be typed, as the confirm names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClaudePane {
    /// The daemon boot the pane was seen on.
    pub(crate) boot_id: String,
    pub(crate) host: String,
    pub(crate) host_id: String,
    /// The tab's label.
    pub(crate) tab: String,
    pub(crate) tab_id: String,
}

/// Where the words went: Enter goes to the same host only while its daemon
/// is the same boot, so a host that restarted or changed gets no Enter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Typed {
    pub(crate) boot_id: String,
    pub(crate) host_id: String,
}

/// Why the app did not take a [`ClaudeCall`].
#[derive(Debug, thiserror::Error)]
pub(crate) enum ClaudeFailure {
    // keep-sorted start
    /// The window could not answer; [`Failure`] is already the wire's shape.
    #[error("OFA could not reach the pane")]
    App(Failure),
    #[error(transparent)]
    Refused(Refusal),
    #[error("The pane's connection did not take the input")]
    Send(#[source] herdr_client::Error),
    #[error(
        "The pane is not the one previewed (OFA's daemon restarted or the pane moved); preview the command again"
    )]
    Stale,
    // keep-sorted end
}

impl From<Failure> for ClaudeFailure {
    fn from(failure: Failure) -> Self {
        Self::App(failure)
    }
}

impl From<Refusal> for ClaudeFailure {
    fn from(refusal: Refusal) -> Self {
        Self::Refused(refusal)
    }
}

/// A previewed command waiting for its send.
struct Pending {
    boot_id: String,
    danger: Danger,
    expires: Instant,
    host_id: String,
    idle_only: bool,
    pane: String,
    tab_id: String,
    text: String,
    token: String,
}

/// The previews not yet sent, oldest first, and the lock one send holds
/// from its words to its Enter, so two sends never interleave in a prompt.
#[derive(Default)]
pub(super) struct Previews {
    pending: Mutex<VecDeque<Pending>>,
    typing: catalog::TypingLock,
}

impl Previews {
    fn keep(&self, pending: Pending, now: Instant) {
        let mut previews = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        previews.retain(|kept| kept.expires > now);
        if previews.len() >= MAX_PENDING {
            previews.pop_front();
        }
        previews.push_back(pending);
    }

    /// Removes and returns the live preview `token` names.
    /// Held from a send's words to its Enter, and around the terminal's
    /// ordinary input, so neither types into the middle of the other.
    pub(super) fn typing(&self) -> catalog::TypingGuard {
        self.typing.hold()
    }

    /// Shares the lock with the windows, whose palette types too.
    pub(super) fn share_typing(&mut self, lock: catalog::TypingLock) {
        self.typing = lock;
    }

    fn take(&self, token: &str, now: Instant) -> Option<Pending> {
        let mut previews = self.pending.lock().unwrap_or_else(PoisonError::into_inner);
        previews.retain(|kept| kept.expires > now);
        let at = previews.iter().position(|kept| {
            crate::remote::devices::same(kept.token.as_bytes(), token.as_bytes())
        })?;
        previews.remove(at)
    }
}

impl Api {
    /// Answers a call to one of the routes, or `None` for any other path.
    pub(super) fn claude_commands(&self, request: &Request, now: Instant) -> Option<Response> {
        let want = match request.path.as_str() {
            CATALOG_PATH => Method::Get,
            PREVIEW_PATH | SEND_PATH => Method::Post,
            _ => return None,
        };
        if request.method != want {
            let message = if want == Method::Get {
                "Use GET"
            } else {
                "Use POST"
            };
            return Some(error(405, "method", message));
        }
        if let Err(response) = self.terminal_gate(request, now) {
            return Some(response);
        }
        Some(match request.path.as_str() {
            CATALOG_PATH => catalog_response(request.header("x-ofa-lang") == Some("vi")),
            PREVIEW_PATH => self.preview_command(request, now),
            _ => self.send_command(request, now),
        })
    }

    fn preview_command(&self, request: &Request, now: Instant) -> Response {
        let shape = "Send {\"id\", \"slots\", \"pane_id\"} and an optional \"host_id\"";
        let Some(body) = parse_body(request) else {
            return error(400, "bad_request", shape);
        };
        let id = body
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| id.len() <= MAX_ROW_ID);
        let slots: Option<Vec<&str>> = body
            .get("slots")
            .and_then(Value::as_array)
            .filter(|slots| slots.len() <= MAX_SLOTS)
            .and_then(|slots| {
                slots
                    .iter()
                    .map(|slot| {
                        slot.as_str()
                            .filter(|slot| slot.chars().count() <= MAX_SLOT_VALUE)
                    })
                    .collect()
            });
        let pane = body.get("pane_id").and_then(bounded_id);
        let (Some(id), Some(slots), Some(pane)) = (id, slots, pane) else {
            return error(400, "bad_request", shape);
        };
        let host = match optional_host_id(&body) {
            Ok(host) => host,
            Err(response) => return response,
        };
        let row = match catalog::find(id) {
            Ok(row) => row,
            Err(refused) => return error(404, "unknown_command", &refused.to_string()),
        };
        let rendered = match catalog::render(row, &slots) {
            Ok(rendered) => rendered,
            Err(refused @ catalog::Error::Excluded { .. }) => {
                return error(403, "excluded", &refused.to_string());
            }
            Err(refused) => return error(400, "bad_command", &refused.to_string()),
        };
        if rendered.host_desktop {
            return error(
                403,
                "host_desktop",
                "This command opens something on the computer, so only the computer can run it",
            );
        }
        // A command to confirm names its host, so the confirm and the
        // typing cannot land on different hosts holding the same pane id.
        if rendered.danger != Danger::None && host.is_none() {
            return error(400, "host_required", "Name the host this command goes to");
        }
        let answer = self.backend.claude(ClaudeCall::Pane {
            danger: rendered.danger,
            host,
            idle_only: rendered.idle_only,
            pane: pane.clone(),
        });
        let place = match answer {
            Ok(ClaudeAnswer::Pane(place)) => place,
            Ok(_) => return failure_response(Failure::Unavailable),
            Err(failure) => return claude_failure(failure),
        };
        let token = match new_token() {
            Some(token) => token,
            None => return error(503, "unavailable", "No random token could be made"),
        };
        self.claude_previews.keep(
            Pending {
                boot_id: place.boot_id,
                danger: rendered.danger,
                expires: now + TOKEN_LIFE,
                host_id: place.host_id.clone(),
                idle_only: rendered.idle_only,
                pane,
                tab_id: place.tab_id,
                text: rendered.text.clone(),
                token: token.clone(),
            },
            now,
        );
        json_response(
            200,
            &json!({
                "danger": danger_name(rendered.danger),
                "host": place.host,
                "host_id": place.host_id,
                "idle_only": rendered.idle_only,
                "tab": place.tab,
                "text": rendered.text,
                "token": token,
            }),
        )
    }

    fn send_command(&self, request: &Request, now: Instant) -> Response {
        let token = parse_body(request).and_then(|body| {
            let confirmed = body.get("confirmed").and_then(Value::as_bool) == Some(true);
            body.get("token")
                .and_then(Value::as_str)
                .filter(|token| token.len() == TOKEN_HEX)
                .map(|token| (token.to_owned(), confirmed))
        });
        let Some((token, confirmed)) = token else {
            return error(400, "bad_request", "Send {\"token\"} from the preview");
        };
        // Taken before anything else, so it is used once whatever follows.
        let Some(pending) = self.claude_previews.take(&token, now) else {
            return error(404, "unknown_token", "Preview the command again");
        };
        if pending.danger != Danger::None && !confirmed {
            return error(400, "confirm_required", "Confirm the command first");
        }
        let _typing = self.claude_previews.typing();
        let typed = match self.backend.claude(ClaudeCall::Words {
            boot_id: pending.boot_id,
            host: pending.host_id,
            idle_only: pending.idle_only,
            pane: pending.pane.clone(),
            tab_id: pending.tab_id,
            text: pending.text.clone(),
        }) {
            Ok(ClaudeAnswer::Typed(typed)) => typed,
            Ok(_) => return failure_response(Failure::Unavailable),
            // The window may still run a job the HTTP side gave up waiting
            // for, so the words may yet arrive. Busy was never queued.
            Err(ClaudeFailure::App(Failure::Unavailable)) => {
                return error(
                    500,
                    "partly_typed",
                    "The command's words may be in Claude's prompt; check there before pressing Enter",
                );
            }
            Err(failure) => return claude_failure(failure),
        };
        self.note_input(now);
        // The HTTP connection's own thread, never the UI thread: Claude's
        // prompt takes the words before Enter submits them.
        std::thread::sleep(SUBMIT_DELAY);
        match self.backend.claude(ClaudeCall::Enter {
            idle_only: pending.idle_only,
            pane: pending.pane,
            typed,
        }) {
            Ok(ClaudeAnswer::Entered) => json_response(200, &json!({ "text": pending.text })),
            // The words are in the prompt: never a 4xx, which says nothing was typed.
            _ => error(
                500,
                "partly_typed",
                "The command's words are still in Claude's prompt; clear them there before pressing Enter",
            ),
        }
    }
}

fn claude_failure(failure: ClaudeFailure) -> Response {
    match failure {
        ClaudeFailure::App(failure) => failure_response(failure),
        ClaudeFailure::Refused(refusal) => error(409, refusal.code(), &refusal.to_string()),
        // The display boundary: the bounded wire message is made here.
        ClaudeFailure::Send(source) => failure_response(Failure::Refused(source.to_string())),
        stale @ ClaudeFailure::Stale => error(409, "stale_preview", &stale.to_string()),
    }
}

fn new_token() -> Option<String> {
    let mut bytes = [0u8; TOKEN_HEX / 2];
    getrandom::fill(&mut bytes).ok()?;
    Some(bytes.iter().map(|byte| format!("{byte:02x}")).collect())
}

fn danger_name(danger: Danger) -> &'static str {
    match danger {
        Danger::Confirm => "confirm",
        Danger::Destructive => "destructive",
        Danger::None => "none",
    }
}

fn catalog_response(vietnamese: bool) -> Response {
    let label = |english: &'static str| {
        if vietnamese {
            vietnamese_of(english)
        } else {
            english
        }
    };
    let groups: Vec<Value> = catalog::Group::ALL
        .iter()
        .map(|group| {
            let rows: Vec<Value> = group
                .rows()
                .iter()
                .filter(|row| !row.host_desktop())
                .map(|row| row_json(row, &label))
                .collect();
            json!({ "id": group.prefix().trim_start_matches('/'), "label": group.label(),
                "prefix": group.prefix(), "rows": rows })
        })
        .collect();
    json_response(200, &json!({ "version": version(), "groups": groups }))
}

fn row_json(row: &Row, label: &impl Fn(&'static str) -> &'static str) -> Value {
    let slots: Vec<Value> = row
        .slots
        .iter()
        .map(|slot| {
            let mut value = json!({ "name": slot.name });
            match slot.kind {
                SlotKind::Choice(options) => {
                    value["kind"] = "choice".into();
                    value["options"] = json!(options);
                }
                SlotKind::Custom { max } => {
                    value["kind"] = "custom".into();
                    value["max"] = max.into();
                }
                SlotKind::Number { min, max } => {
                    value["kind"] = "number".into();
                    value["min"] = min.into();
                    value["max"] = max.into();
                }
                SlotKind::ProfileName => value["kind"] = "profile_name".into(),
                SlotKind::Prose { max } => {
                    value["kind"] = "prose".into();
                    value["max"] = max.into();
                }
                SlotKind::Word => value["kind"] = "word".into(),
            }
            value
        })
        .collect();
    let surface = match row.surface {
        Surface::HostDesktop => "host_desktop",
        Surface::Inline => "inline",
        Surface::PaneInteractive => "pane_interactive",
    };
    json!({
        "danger": danger_name(row.danger()),
        "id": row.id,
        "idle_only": row.idle_only(),
        "label": label(row.label),
        "section": label(row.section.label()),
        "slots": slots,
        "surface": surface,
        "template": row.template,
    })
}

/// Changes whenever a row does, so a phone can tell its cached list is stale.
fn version() -> String {
    // FNV-1a: stable across builds, unlike the standard hasher.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for row in catalog::all() {
        let json = row_json(row, &|english| english).to_string();
        for byte in json.bytes().chain([0]) {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{hash:016x}")
}
