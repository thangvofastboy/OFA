//! `discord link` and `discord unlink`: tie the caller's agent tab to a
//! Discord channel, or end it. Who may give orders there is the allowlist in
//! `ofa-discord.toml`, which only the user edits.
use crate::{
    HerdrWindow,
    control::protocol::{Caller, ErrorCode, Response},
};
use gpui::App;

pub(super) fn run(
    view: &HerdrWindow,
    caller: &Caller,
    channel: Option<&str>,
    cx: &mut App,
) -> Response {
    let Some(pane) = caller.pane_id.as_deref() else {
        return Response::error(
            ErrorCode::InvalidRequest,
            "Run this inside an agent's pane (HERDR_PANE_ID is not set)",
        );
    };
    // Strict when the caller names its daemon, and only on the selected host,
    // whose state `link` reads: never a same-named pane in another session.
    let workspace = match super::selected_workspace(view, caller) {
        Ok(workspace) => workspace,
        Err(response) => return response,
    };
    let result = match channel {
        Some(channel) => crate::discord::link(view, &workspace, pane, channel, cx),
        None => crate::discord::unlink(view, &workspace, pane, cx),
    };
    match result {
        Ok(message) => Response::done(message),
        Err(reason) => Response::error(ErrorCode::InvalidRequest, reason),
    }
}
