//! `cleanup junk`: reads junk process clean up's state off the UI thread,
//! and with `list` looks once at this machine's processes, claiming and
//! signalling nothing. The state is app-global, so `--window` only picks
//! whose config is read, which every window shares.
use super::super::{Watches, socket, window_for};
use crate::{
    config::Cleanup,
    control::protocol::{
        Caller, ErrorCode, Response,
        cleanup::{JunkStatus, Listing, Reply},
    },
    housekeeping::{
        run::{self, ActiveRun},
        schedule, state,
    },
    junk::Sample,
};
use chrono::{DateTime, Utc};
use gpui::App;
use std::{
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

/// How long reading the state file and the look may take before the
/// request times out.
const READ_WITHIN: Duration = Duration::from_secs(10);

/// The look `--list` runs off the UI thread, or why there is none.
type Look =
    Result<Box<dyn FnOnce() -> Result<Sample, crate::junk::Error> + Send>, state::SkipReason>;

pub(in crate::control::server) fn serve(
    caller: &Caller,
    list: bool,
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
    let look: Option<Look> = list.then(|| sampler(cx));
    let running = run::active();
    let since_launch = schedule::since_launch();
    let slot: Arc<Mutex<Option<Response>>> = Arc::default();
    let done = slot.clone();
    cx.background_executor()
        .spawn(async move {
            let listing = look.map(|look| listing(look.map(|look| look())));
            let response = answer(
                state::read(),
                &cleanup,
                running,
                (Utc::now(), since_launch),
                listing,
            );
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

#[cfg(target_os = "linux")]
fn sampler(cx: &App) -> Look {
    crate::window::junk_sampler(cx).map(|look| Box::new(look) as Box<_>)
}

#[cfg(not(target_os = "linux"))]
fn sampler(_: &App) -> Look {
    Err(state::SkipReason::Unsupported)
}

/// What a look gave, as the reply carries it.
pub(super) fn listing(
    looked: Result<Result<Sample, crate::junk::Error>, state::SkipReason>,
) -> Listing {
    match looked {
        Ok(Ok(sample)) => Listing::Listed { sample },
        Ok(Err(error)) => Listing::Failed {
            error: error.to_string(),
        },
        Err(reason) => Listing::Skipped { reason },
    }
}

/// The reply to what reading the state file gave.
pub(super) fn answer(
    read: crate::Result<state::Read>,
    cleanup: &Cleanup,
    running: Option<ActiveRun>,
    (now, since_launch): (DateTime<Utc>, Duration),
    list: Option<Listing>,
) -> Response {
    match read {
        Ok(read) => {
            let mut status = JunkStatus::new(&read, cleanup, running, now, since_launch);
            status.list = list;
            Response::Cleanup {
                reply: Reply::Junk {
                    status: Box::new(status),
                },
            }
        }
        Err(error) => Response::error(
            ErrorCode::Failed,
            format!("Could not read junk process clean up's state: {error}"),
        ),
    }
}
