//! The PC app's own routes for paired phones: its layout and theme, the
//! bell, window focus, a browser tab, caffeine and the clipboard.
use super::{Answer, Call, Op, expect_json, pc, read};
use crate::{
    caffeine::{Cup, Mode},
    remote::{
        api::{Api, Failure, error, parse_body},
        http::{Method, Request, Response},
    },
};
use gpui::App;
use serde_json::{Value, json};
use std::time::Instant;

const MAX_CLIPBOARD_BYTES: usize = 64 * 1024;

/// The call a request to one of these routes asks for, its refusal, or
/// `None` for any other path.
pub(super) fn call(api: &Api, request: &Request, now: Instant) -> Result<Option<Call>, Response> {
    let is_get = request.method == Method::Get;
    let call = match (request.path.as_str(), is_get) {
        ("/api/app/state", true) => Call::AppState,
        ("/api/app/state", false) => return Err(error(405, "method", "Use GET")),
        ("/api/app/theme", false) => {
            api.secret_gate(request, now)?;
            let raw = parse_body(request)
                .and_then(|b| b.get("theme").and_then(Value::as_str).map(str::to_owned));
            let Some(name) = raw.as_deref().and_then(|v| pc::validate_theme_name(v).ok()) else {
                return Err(error(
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
            return Err(error(405, "method", "Use POST"));
        }
        ("/api/app/bell", false) => {
            api.secret_gate(request, now)?;
            Call::AppBell
        }
        ("/api/app/focus", false) => {
            api.secret_gate(request, now)?;
            Call::AppFocus
        }
        ("/api/app/browser/open", false) => {
            api.terminal_gate(request, now)?;
            let raw = parse_body(request)
                .and_then(|b| b.get("url").and_then(Value::as_str).map(str::to_owned))
                .filter(|s| !s.trim().is_empty());
            if let Some(ref url) = raw
                && let Err(msg) = pc::validate_browser_url(url)
            {
                return Err(error(400, "bad_request", msg));
            }
            Call::AppBrowserOpen(raw)
        }
        ("/api/caffeine", true) => Call::CaffeineGet,
        ("/api/caffeine", false) => {
            api.secret_gate(request, now)?;
            let mode = parse_body(request)
                .and_then(|b| b.get("mode").and_then(Value::as_str).map(str::to_owned));
            Call::CaffeineSet(mode)
        }
        ("/api/clipboard", true) => {
            api.secret_gate(request, now)?;
            Call::ClipboardGet
        }
        ("/api/clipboard", false) => {
            api.secret_gate(request, now)?;
            let Some(text) = parse_body(request)
                .and_then(|b| b.get("text").and_then(Value::as_str).map(str::to_owned))
            else {
                return Err(error(400, "bad_request", "Send {\"text\"}"));
            };
            // The text is bounded by the body cap, `http::MAX_BODY` (8 KiB):
            // a larger request is refused with 413 before it reaches here.
            Call::ClipboardSet(text)
        }
        _ => return Ok(None),
    };
    Ok(Some(call))
}

/// Runs these routes' calls, handing any other to the reads.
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
        Call::ClipboardGet => expect_json(ui_call(Op::ClipboardGet)?),
        Call::ClipboardSet(text) => expect_json(ui_call(Op::ClipboardSet(text))?),
        other => read::execute(other, ui_call),
    }
}

/// Caffeine's state, on the UI thread.
pub(super) fn caffeine(cx: &App) -> Answer {
    Answer::Json(caffeine_json(crate::caffeine::cup(cx)))
}

/// Sets caffeine to `mode` and says its state, on the UI thread.
pub(super) fn set_caffeine(cx: &mut App, mode: Option<Mode>) -> Answer {
    crate::caffeine::set_mode(cx, mode, |err, _| {
        tracing::warn!(%err, "Phone caffeine request failed");
    });
    caffeine(cx)
}

/// The clipboard's text, cut to 64 KiB, on the UI thread.
pub(super) fn clipboard(cx: &App) -> Answer {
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
    Answer::Json(json!({
        "text": text,
        "truncated": truncated,
    }))
}

/// Puts `text` on the clipboard, on the UI thread.
pub(super) fn set_clipboard(cx: &mut App, text: String) -> Answer {
    let bytes = text.len();
    cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
    Answer::Json(json!({ "ok": true, "bytes": bytes }))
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
