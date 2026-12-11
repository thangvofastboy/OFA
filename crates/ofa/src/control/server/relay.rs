//! Requests another program relays to the app (`Caller::via`), refused
//! while the switch that allows that relay is off.

use crate::control::protocol::{Caller, ErrorCode, Response, Via};
use crate::{
    HerdrWindow,
    i18n::{tr, trf},
    window::Flash,
};
use gpui::{App, Context};

/// The answer refusing `via`, or `None` when the app serves it.
pub(super) fn refusal(via: &Via, cx: &App) -> Option<Response> {
    if !via.is_valid() {
        return Some(Response::error(
            ErrorCode::InvalidRequest,
            "The relayed client name must be printable and short",
        ));
    }
    match via {
        Via::Mcp { .. } => mcp(cx),
    }
}

/// Flashes who asked once a relayed request opened a dialog for the user.
pub(super) fn announce(view: &mut HerdrWindow, caller: &Caller, cx: &mut Context<HerdrWindow>) {
    let Some(Via::Mcp { client }) = &caller.via else {
        return;
    };
    let text: String = match client {
        Some(client) => trf("Requested by {}", &[client]),
        None => tr("Requested by MCP client").to_owned(),
    };
    view.show_flash(Flash::warning(text), cx);
}

/// Frontmost window's `[features] mcp` setting; fails closed when off or without a window.
fn mcp(cx: &App) -> Option<Response> {
    let enabled = super::main_windows(cx)
        .first()
        .and_then(|handle| handle.read(cx).ok())
        .map(|view| view.config.features.mcp);
    match enabled {
        Some(true) => None,
        Some(false) => Some(Response::error(
            ErrorCode::Unsupported,
            "The MCP server is off; turn on MCP server in OFA's Settings > General",
        )),
        None => Some(Response::error(
            ErrorCode::NoWindow,
            "OFA has no window open to check [features] mcp",
        )),
    }
}
