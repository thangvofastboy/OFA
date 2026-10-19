//! `retry`: opens the dispatch dialog again for the issue of a run that
//! ended, in the orchestrator of this window that lists it. Nothing is
//! dispatched until the user confirms the dialog.
use super::flows::bring_forward;
use crate::{
    HerdrWindow,
    control::protocol::{ErrorCode, Response},
    orchestrator::{MAX_NOTE, RetryRefusal},
};
use gpui::{Context, Window};

pub(super) fn open(
    view: &mut HerdrWindow,
    run: &str,
    note: &str,
    window: &mut Window,
    cx: &mut Context<HerdrWindow>,
) -> Response {
    let run = run.trim();
    if run.is_empty() || run.chars().count() > crate::ledger::MAX_RUN_CHARS {
        return Response::error(ErrorCode::InvalidRequest, "Name the run to dispatch again");
    }
    if note.len() > MAX_NOTE {
        return Response::error(ErrorCode::InvalidRequest, "The note is too long");
    }
    let note: String = note
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .collect();
    match view.open_retry(run, note.trim(), window, cx) {
        Some(Ok(())) => {
            bring_forward(window, cx);
            Response::done(format!(
                "Opened the dispatch dialog for run {run}'s issue; confirm it in OFA"
            ))
        }
        Some(Err(refusal)) => Response::error(code(&refusal), refusal.to_string()),
        None => Response::error(
            ErrorCode::NotFound,
            format!(
                "No orchestrator in this window lists run {run}; open its repository's orchestrator first"
            ),
        ),
    }
}

fn code(refusal: &RetryRefusal) -> ErrorCode {
    match refusal {
        RetryRefusal::NotFound(_) | RetryRefusal::Unlisted(_) => ErrorCode::NotFound,
        RetryRefusal::Live(_) => ErrorCode::Busy,
    }
}
