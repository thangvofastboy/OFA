//! `claude open` and `claude status`: the Claude session drawer, and the
//! Claude Code session of a pane. A status read opens files, so it runs on the
//! background executor and the request waits for it, parked, never blocking
//! the UI thread. It reads this machine's session only.
use super::{Watches, in_free_window, socket, window_for};
use crate::i18n::tr;
use crate::{
    HerdrWindow,
    control::protocol::{
        Call, Caller, ErrorCode, Response,
        claude::{ClaudeOp, Reply, STATUS_WITHIN_SECONDS},
    },
    window::claude_control::Refusal,
};
use gpui::{App, Context, Window};
use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

mod read;
#[cfg(test)]
mod tests;

/// The longest pane id taken from a request.
const MAX_PANE_ID: usize = 128;

pub(super) fn serve(
    call: Call<ClaudeOp>,
    incoming: socket::Incoming,
    watches: &mut Watches,
    cx: &mut App,
) {
    let Call { caller, op } = call;
    match op {
        ClaudeOp::Open => incoming.respond(in_free_window(&caller, cx, |view, window, cx| {
            open(view, &caller, window, cx)
        })),
        ClaudeOp::Status { pane } => status(caller, pane, incoming, watches, cx),
        ClaudeOp::Activity { pane } => activity(caller, pane, incoming, watches, cx),
    }
}

fn refused(refusal: &Refusal) -> Response {
    let code = match refusal {
        Refusal::OtherSession => ErrorCode::WorkspaceNotFound,
        Refusal::CleanupBusy => ErrorCode::Busy,
        Refusal::NotLocal | Refusal::NoSocket => ErrorCode::Failed,
    };
    let text = match refusal {
        Refusal::CleanupBusy => {
            tr("Clean up is running a command as the administrator. Wait for it to finish.")
        }
        Refusal::NoSocket => tr("The window's Herdr connection has no socket to ask"),
        Refusal::NotLocal => tr(
            "Claude session details read this computer's files; this window shows another computer",
        ),
        Refusal::OtherSession => tr(
            "This window shows another Herdr session than yours; `ofa window list` shows the others",
        ),
    };
    Response::error(code, text)
}

fn open(
    view: &mut HerdrWindow,
    caller: &Caller,
    window: &mut Window,
    cx: &mut Context<HerdrWindow>,
) -> Response {
    if let Err(refusal) = view.control_claude_daemon(caller.daemon_socket.as_deref()) {
        return refused(&refusal);
    }
    match view.control_open_claude_drawer(window, cx) {
        Ok(already_open) => Response::Claude {
            reply: Reply::Opened { already_open },
        },
        Err(refusal) => refused(&refusal),
    }
}

/// The pane to read: the one named, else the caller's own.
fn pane_of(named: Option<String>, caller: &Caller) -> Result<String, Response> {
    let pane = named.or_else(|| caller.pane_id.clone()).ok_or_else(|| {
        Response::error(
            ErrorCode::InvalidRequest,
            "No pane: run this in a Herdr pane, or pass --pane ID",
        )
    })?;
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.');
    if pane.is_empty() || pane.len() > MAX_PANE_ID || !pane.chars().all(plain) {
        return Err(Response::error(
            ErrorCode::InvalidRequest,
            "That is not a pane ID",
        ));
    }
    Ok(pane)
}

fn status(
    caller: Caller,
    pane: Option<String>,
    incoming: socket::Incoming,
    watches: &mut Watches,
    cx: &mut App,
) {
    let pane = match pane_of(pane, &caller) {
        Ok(pane) => pane,
        Err(response) => return incoming.respond(response),
    };
    let handle = match window_for(&caller, cx) {
        Ok(handle) => handle,
        Err(response) => return incoming.respond(response),
    };
    let daemon = match handle.read_with(cx, |view, _| {
        view.control_claude_daemon(caller.daemon_socket.as_deref())
    }) {
        Ok(Ok(daemon)) => daemon,
        Ok(Err(refusal)) => return incoming.respond(refused(&refusal)),
        Err(_) => {
            return incoming.respond(Response::error(ErrorCode::NoWindow, "The window closed"));
        }
    };
    let slot: Arc<Mutex<Option<Response>>> = Arc::default();
    let done = slot.clone();
    cx.background_executor()
        .spawn(async move {
            let response = answer(read::read(&daemon.0, daemon.1.as_deref(), &pane));
            *done.lock().unwrap_or_else(PoisonError::into_inner) = Some(response);
        })
        .detach();
    watches.add(
        incoming,
        Duration::from_secs(STATUS_WITHIN_SECONDS),
        move |_| slot.lock().unwrap_or_else(PoisonError::into_inner).take(),
        Response::error(ErrorCode::Timeout, "OFA did not answer in time"),
        cx,
    );
}

fn answer(read: Result<crate::control::protocol::claude::Status, read::Error>) -> Response {
    match read {
        Ok(status) => Response::Claude {
            reply: Reply::Status {
                status: Box::new(status),
            },
        },
        Err(error) => Response::error(error.code(), error.to_string()),
    }
}

fn activity(
    caller: Caller,
    pane: Option<String>,
    incoming: socket::Incoming,
    watches: &mut Watches,
    cx: &mut App,
) {
    let pane = match pane_of(pane, &caller) {
        Ok(pane) => pane,
        Err(response) => return incoming.respond(response),
    };
    let handle = match window_for(&caller, cx) {
        Ok(handle) => handle,
        Err(response) => return incoming.respond(response),
    };
    let daemon = match handle.read_with(cx, |view, _| {
        view.control_claude_daemon(caller.daemon_socket.as_deref())
    }) {
        Ok(Ok(daemon)) => daemon,
        Ok(Err(refusal)) => return incoming.respond(refused(&refusal)),
        Err(_) => {
            return incoming.respond(Response::error(ErrorCode::NoWindow, "The window closed"));
        }
    };
    let slot: Arc<Mutex<Option<Response>>> = Arc::default();
    let done = slot.clone();
    cx.background_executor()
        .spawn(async move {
            let response = match read::read_activity(&daemon.0, daemon.1.as_deref(), &pane) {
                Ok(activity) => Response::Claude {
                    reply: Reply::Activity {
                        activity: Box::new(activity),
                    },
                },
                Err(error) => Response::error(error.code(), error.to_string()),
            };
            *done.lock().unwrap_or_else(PoisonError::into_inner) = Some(response);
        })
        .detach();
    watches.add(
        incoming,
        Duration::from_secs(STATUS_WITHIN_SECONDS),
        move |_| slot.lock().unwrap_or_else(PoisonError::into_inner).take(),
        Response::error(ErrorCode::Timeout, "OFA did not answer in time"),
        cx,
    );
}
