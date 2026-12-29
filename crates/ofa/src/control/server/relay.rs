// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/control/server/relay.rs.
// Changes: only the MCP relay; the switch is read with `read_with`.
//! Requests another program relays to the app ([`Caller::via`]), refused
//! while the switch that allows that relay is off.

use crate::control::protocol::{Caller, ErrorCode, Response, relay::Via};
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
        Via::Remote { .. } => None,
    }
}

/// Every window reads the same config file, so the frontmost one's copy
/// says whether the switch is on. Without a window nothing is read and the
/// request is refused: the switch is off unless the app can see it is on.
fn mcp(cx: &App) -> Option<Response> {
    let enabled = super::main_windows(cx).first().and_then(|handle| {
        handle
            .read_with(cx, |view, _| view.config.features.mcp)
            .ok()
    });
    match enabled {
        Some(true) => None,
        Some(false) => Some(Response::error(
            ErrorCode::Unsupported,
            "The MCP server is off; turn on MCP server in OFA's Settings > General",
        )),
        None => Some(Response::error(
            ErrorCode::NoWindow,
            "OFA has no window open, so it cannot tell whether the MCP server is on",
        )),
    }
}

/// Says who asked, once a relayed request opened a dialog: the dialog names
/// only what it would do, and the person should know a program, not they,
/// started it. Direct requests come from the person's own terminal.
pub(super) fn announce(
    view: &mut HerdrWindow,
    caller: &Caller,
    response: &Response,
    cx: &mut Context<HerdrWindow>,
) {
    let (Some(Via::Mcp { client }), Response::Done { .. }) = (&caller.via, response) else {
        return;
    };
    let text = match client {
        Some(client) => trf(
            "{} asked for this dialog; nothing happens until you confirm",
            &[client],
        ),
        None => tr("An MCP client asked for this dialog; nothing happens until you confirm").into(),
    };
    view.show_flash(Flash::warning(text), cx);
}

#[cfg(test)]
mod tests;
