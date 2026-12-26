//! `cleanup auto`: reads automatic clean up's state file off the UI thread
//! and answers with what it is set to and has done. It writes nothing and
//! starts nothing; the state is app-global, so `--window` only picks whose
//! config is read, which every window shares.
use super::super::{Watches, socket, window_for};
use crate::{
    config::Cleanup,
    control::protocol::{
        Caller, ErrorCode, Response,
        cleanup::{AutoStatus, Reply},
    },
    housekeeping::{
        run::{self, ActiveRun},
        schedule, state,
    },
};
use chrono::{DateTime, Utc};
use gpui::App;
use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

/// How long reading the state file may take before the request times out.
const READ_WITHIN: Duration = Duration::from_secs(10);

pub(in crate::control::server) fn serve(
    caller: &Caller,
    incoming: socket::Incoming,
    watches: &mut Watches,
    cx: &mut App,
) {
    let handle = match window_for(caller, cx) {
        Ok(handle) => handle,
        Err(response) => return incoming.respond(response),
    };
    let Ok(cleanup) = handle.read_with(cx, |view, _| view.config.cleanup.clone()) else {
        return incoming.respond(Response::error(ErrorCode::NoWindow, "The window closed"));
    };
    let running = run::active();
    let since_launch = schedule::since_launch();
    let slot: Arc<Mutex<Option<Response>>> = Arc::default();
    let done = slot.clone();
    cx.background_executor()
        .spawn(async move {
            let response = answer(state::read(), &cleanup, running, Utc::now(), since_launch);
            *done.lock().unwrap_or_else(PoisonError::into_inner) = Some(response);
        })
        .detach();
    watches.add(
        incoming,
        READ_WITHIN,
        move |_| slot.lock().unwrap_or_else(PoisonError::into_inner).take(),
        Response::error(ErrorCode::Timeout, "OFA did not answer in time"),
        cx,
    );
}

/// The reply to what reading the state file gave.
pub(super) fn answer(
    read: crate::Result<state::Read>,
    cleanup: &Cleanup,
    running: Option<ActiveRun>,
    now: DateTime<Utc>,
    since_launch: Duration,
) -> Response {
    match read {
        Ok(read) => Response::Cleanup {
            reply: Reply::Auto {
                status: Box::new(AutoStatus::new(&read, cleanup, running, now, since_launch)),
            },
        },
        Err(error) => Response::error(
            ErrorCode::Failed,
            format!("Could not read automatic clean up's state: {error}"),
        ),
    }
}
