//! `message send`: opens the app's question about typing the caller's text
//! into another agent's pane. The agent gets it only once the user confirms.
use super::{flows::bring_forward, not_found};
use crate::{
    HerdrWindow,
    agent_message::{
        AgentMessage, Error,
        allow::Allowances,
        log::{self, Entry, Outcome},
    },
    control::protocol::{Caller, ErrorCode, Response},
};
use gpui::{App, Context, Window};
use std::time::Instant;

pub(super) fn ask(
    view: &mut HerdrWindow,
    caller: &Caller,
    to: &str,
    text: &str,
    window: &mut Window,
    cx: &mut Context<HerdrWindow>,
) -> Response {
    let Some(snapshot) = view.live.snapshot.as_deref() else {
        return not_found("The window has no state from that host yet");
    };
    let message = match AgentMessage::new(snapshot, caller.pane_id.as_deref(), to, text) {
        Ok(message) => message,
        Err(error) => {
            let entry = Entry::new(
                caller.pane_id.as_deref(),
                to,
                text,
                Outcome::Refused,
                Some(error.to_string()),
            );
            log::record_in_background(entry, cx);
            return Response::error(code(&error), error.to_string());
        }
    };
    if cx
        .default_global::<Allowances>()
        .permits(&message, Instant::now())
    {
        return match view.deliver_agent_message(&message) {
            Ok(()) => {
                log::record_in_background(message.entry(Outcome::Auto, None), cx);
                Response::done("Sent; an allowance given earlier covers this pair")
            }
            Err(error) => {
                log::record_in_background(
                    message.entry(Outcome::Failed, Some(error.to_string())),
                    cx,
                );
                Response::error(ErrorCode::NotFound, error.to_string())
            }
        };
    }
    if !view.ask_to_send_message(message, window, cx) {
        return Response::error(
            ErrorCode::WindowBusy,
            "A dialog is open in the window; close it first",
        );
    }
    bring_forward(window, cx);
    Response::done("Asked in OFA whether to send the message; the agent gets it once you confirm")
}

fn code(error: &Error) -> ErrorCode {
    match error {
        Error::NoAgent { .. } => ErrorCode::NotFound,
        Error::Empty | Error::TooLong { .. } | Error::ToSelf => ErrorCode::InvalidRequest,
    }
}

/// Ends every standing allowance to message without asking.
pub(super) fn revoke(cx: &mut App) -> Response {
    let ended = cx.default_global::<Allowances>().revoke_all(Instant::now());
    Response::done(format!("Ended {ended} standing message allowances"))
}
