//! `cleanup open` and `cleanup status`: the Clean up drawer of the window.
//! The scan is the drawer's own, run on this machine's session only; a
//! request never starts a second one, and reading never opens or scans.
//! Deleting has no request: it stays behind the drawer's confirmation.
//! `cleanup auto` reads automatic clean up's state, and `cleanup junk`
//! junk process clean up's, app-wide.
use super::{Watches, deadline, in_free_window, socket, window_for};
use crate::{
    HerdrWindow,
    cleanup::State,
    control::protocol::{
        Call, Caller, ErrorCode, Response,
        cleanup::{CleanupOp, Reply},
    },
    pull_request::Origin,
};
use gpui::{App, Context, Window};
use std::{
    path::Path,
    time::{Duration, Instant},
};

mod auto;
mod junk;
#[cfg(test)]
mod tests;

pub(super) fn serve(
    call: Call<CleanupOp>,
    incoming: socket::Incoming,
    watches: &mut Watches,
    cx: &mut App,
) {
    let Call { caller, op } = call;
    match op {
        CleanupOp::Auto {} => auto::serve(&caller, incoming, watches, cx),
        CleanupOp::Junk { list } => junk::serve(&caller, list, incoming, watches, cx),
        CleanupOp::Open => incoming.respond(in_free_window(&caller, cx, |view, window, cx| {
            open(view, &caller, window, cx)
        })),
        CleanupOp::Status { wait_seconds } => status(caller, wait_seconds, incoming, watches, cx),
    }
}

fn open(
    view: &mut HerdrWindow,
    caller: &Caller,
    window: &mut Window,
    cx: &mut Context<HerdrWindow>,
) -> Response {
    if let Err(refused) = own_session(view, caller) {
        return refused;
    }
    let already_open = view.control_open_cleanup(crate::window::ScanOrigin::Control, window, cx);
    open_answer(already_open, view.control_cleanup_state())
}

/// What `cleanup open` answers, given the drawer's `state` after it. A new
/// drawer whose scan could not even start, such as while another window
/// scans, opened nothing to wait for, so it is a failure.
fn open_answer(already_open: bool, state: State) -> Response {
    match state {
        State::Failed { message, reason } if !already_open => {
            let why = reason.why();
            Response::error(
                ErrorCode::Failed,
                match message {
                    Some(message) => format!("Clean up could not scan: {why}: {message}"),
                    None => format!("Clean up could not scan: {why}"),
                },
            )
        }
        _ => Response::Cleanup {
            reply: Reply::Opened { already_open },
        },
    }
}

/// The drawer's state, for a caller whose session this window shows.
fn read(view: &HerdrWindow, caller: &Caller) -> Result<State, Response> {
    own_session(view, caller)?;
    Ok(view.control_cleanup_state())
}

/// What a status reply holds besides the state.
#[derive(Debug)]
struct Shown {
    hidden: bool,
    host: Option<String>,
}

/// [`read`], whether the drawer is hidden, and the device it scanned.
fn look(view: &HerdrWindow, caller: &Caller) -> Result<(State, Shown), Response> {
    let state = read(view, caller)?;
    let shown = Shown {
        hidden: view.control_cleanup_hidden(),
        host: view.control_cleanup_host(),
    };
    Ok((state, shown))
}

/// What a request answers with now: the state once it is final or `--wait`
/// ran out (the caller reads an unfinished one as "not yet"), a refusal at
/// once, else nothing, which keeps it waiting.
fn answer(read: Result<(State, Shown), Response>, out_of_time: bool) -> Option<Response> {
    match read {
        Err(refused) => Some(refused),
        Ok((state, shown)) if state.settled() || out_of_time => Some(reply(state, shown)),
        Ok(_) => None,
    }
}

/// Clean up means this machine's own session. A window showing another
/// session of the machine, or another host, is refused, so a request never
/// reads or opens a drawer of a session that is not the caller's.
fn own_session(view: &HerdrWindow, caller: &Caller) -> Result<(), Response> {
    if let Some(daemon) = &caller.daemon_socket
        && !view.shows_daemon(Path::new(daemon))
    {
        return Err(Response::error(
            ErrorCode::WorkspaceNotFound,
            "This window shows another Herdr session than yours; `ofa window list` shows the others",
        ));
    }
    if view.pr_origin() != Some(Origin::Local) {
        return Err(Response::error(
            ErrorCode::Failed,
            "Clean up scans this machine's own Herdr session, which this window does not show",
        ));
    }
    Ok(())
}

fn reply(state: State, Shown { hidden, host }: Shown) -> Response {
    Response::Cleanup {
        reply: Reply::Status {
            hidden,
            host,
            state,
        },
    }
}

fn status(
    caller: Caller,
    wait_seconds: u64,
    incoming: socket::Incoming,
    watches: &mut Watches,
    cx: &mut App,
) {
    let handle = match window_for(&caller, cx) {
        Ok(handle) => handle,
        Err(response) => return incoming.respond(response),
    };
    // The drawer is looked up on every check: a removal ends in a rescan,
    // which replaces it.
    let look = move |cx: &mut App| {
        handle
            .read_with(cx, |view, _| look(view, &caller))
            .unwrap_or_else(|_| Err(Response::error(ErrorCode::NoWindow, "The window closed")))
    };
    let wait = Duration::from_secs(wait_seconds);
    let until = deadline(wait, Instant::now());
    watches.add(
        incoming,
        wait,
        move |cx| answer(look(cx), Instant::now() >= until),
        Response::error(ErrorCode::Timeout, "OFA did not answer in time"),
        cx,
    );
}
