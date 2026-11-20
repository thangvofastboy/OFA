//! `discord link` and `discord unlink`: tie the caller's agent tab to a
//! Discord channel, or end it. Who may give orders there is the allowlist in
//! `ofa-discord.toml`, which only the user edits. Linking lets people in a
//! channel type into an agent, so it only opens the app's question; the link
//! exists once the user says yes. Unlinking only removes access, so it acts.
use super::flows::bring_forward;
use crate::{
    HerdrWindow,
    control::protocol::{Caller, ErrorCode, Response},
};
use gpui::{App, Context, Window};

/// The caller's pane and its workspace on the window's selected host.
fn caller_agent_pane<'a>(
    view: &HerdrWindow,
    caller: &'a Caller,
) -> Result<(&'a str, String), Response> {
    let Some(pane) = caller.pane_id.as_deref() else {
        return Err(Response::error(
            ErrorCode::InvalidRequest,
            "Run this inside an agent's pane (HERDR_PANE_ID is not set)",
        ));
    };
    // Strict when the caller names its daemon, and only on the selected host,
    // whose state `link` reads: never a same-named pane in another session.
    let workspace = super::selected_workspace(view, caller)?;
    Ok((pane, workspace))
}

pub(super) fn link(
    view: &mut HerdrWindow,
    caller: &Caller,
    channel: &str,
    window: &mut Window,
    cx: &mut Context<HerdrWindow>,
) -> Response {
    let (pane, workspace) = match caller_agent_pane(view, caller) {
        Ok(found) => found,
        Err(response) => return response,
    };
    let pending = match crate::discord::prepare_link(view, &workspace, pane, channel, cx) {
        Ok(pending) => pending,
        Err(error) => return Response::error(ErrorCode::InvalidRequest, error.to_string()),
    };
    if !view.ask_to_link_discord(pending, window, cx) {
        return Response::error(
            ErrorCode::WindowBusy,
            "A dialog is open in the window; close it first",
        );
    }
    bring_forward(window, cx);
    Response::done(
        "Asked in OFA whether to link the tab to the channel; it is linked once you confirm",
    )
}

pub(super) fn unlink(view: &HerdrWindow, caller: &Caller, cx: &mut App) -> Response {
    let (pane, workspace) = match caller_agent_pane(view, caller) {
        Ok(found) => found,
        Err(response) => return response,
    };
    match crate::discord::unlink(view, &workspace, pane, cx) {
        Ok(message) => Response::done(message),
        Err(error) => Response::error(ErrorCode::InvalidRequest, error.to_string()),
    }
}
