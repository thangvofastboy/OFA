//! `autopilot stop`: the emergency stop, answered at once by the app
//! itself, whatever window shows what. It only turns autopilots off, so it
//! needs no confirmation and acts in no window.
use crate::control::protocol::{ErrorCode, Response};
use gpui::App;

pub(super) fn stop(cx: &mut App) -> Response {
    match crate::autopilot::emergency_stop(cx) {
        Ok(stopped) => Response::done(message(&stopped)),
        Err(error) => Response::error(ErrorCode::Unsupported, error.to_string()),
    }
}

/// What the stop reports.
pub(super) fn message(stopped: &crate::autopilot::Stopped) -> String {
    match stopped.companies.as_slice() {
        [] => format!(
            "No autopilot was proposing; {} waiting proposals cleared",
            stopped.cleared
        ),
        companies => format!(
            "Autopilot stopped for {}; {} waiting proposals cleared",
            companies.join(", "),
            stopped.cleared
        ),
    }
}
