//! `routine run`: opens a routine's filled-in dispatch dialog, as its
//! notice or Settings' Run now does. Nothing is dispatched until the user
//! confirms the dialog.
use super::{find, flows::bring_forward};
use crate::{
    HerdrWindow,
    control::protocol::{Caller, ErrorCode, Response},
    routines::Error,
};
use gpui::{Context, Window};

/// The longest routine name a request may carry.
const MAX_NAME: usize = 256;

pub(super) fn open(
    view: &mut HerdrWindow,
    caller: &Caller,
    name: &str,
    company: Option<&str>,
    window: &mut Window,
    cx: &mut Context<HerdrWindow>,
) -> Response {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Response::error(ErrorCode::InvalidRequest, "Name the routine to run");
    }
    if company.is_some_and(|slug| !crate::company::valid_id(slug)) {
        return Response::error(ErrorCode::InvalidRequest, "That is not a company slug");
    }
    // A routine without a repository opens in the caller's workspace when
    // the window shows it on its selected host.
    let workspace = find(view, caller)
        .ok()
        .filter(|found| found.index == view.selected_endpoint)
        .map(|found| found.workspace.workspace_id.clone());
    match view.open_routine(company, name, workspace, window, cx) {
        Ok(slug) => {
            crate::routines::record_manual(&slug, name, cx);
            bring_forward(window, cx);
            Response::done(format!(
                "Opened the dispatch dialog of routine {name}; confirm it in OFA"
            ))
        }
        Err(error) => Response::error(code(&error), error.to_string()),
    }
}

fn code(error: &Error) -> ErrorCode {
    match error {
        Error::UnknownCompany { .. }
        | Error::UnknownMember { .. }
        | Error::UnknownRoutine { .. }
        | Error::WorkspaceNotFound { .. }
        | Error::NoWorkspace => ErrorCode::NotFound,
        Error::NoWindow => ErrorCode::NoWindow,
        Error::InactiveCompany { .. } | Error::NotADispatch { .. } => ErrorCode::InvalidRequest,
        Error::Unsupported => ErrorCode::Unsupported,
    }
}
