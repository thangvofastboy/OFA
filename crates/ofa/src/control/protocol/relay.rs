// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-control-protocol/src/protocol.rs
// (`Via`, `Request::via`). Changes: only the MCP relay; OFA lends no machines.
//! What relayed a request to the app: absent when a person or script ran
//! `ofa` directly, `mcp` when `ofa mcp` asked for an MCP client. Any local
//! process can claim or omit it, so it decides what the app shows and which
//! switch applies, never who may ask.

#[cfg(any(unix, test))]
use super::Request;
use serde::{Deserialize, Serialize};

/// The longest MCP client name a request carries.
pub(crate) const MAX_CLIENT_NAME: usize = 64;

/// A relay between whoever asks and the app.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Via {
    /// `ofa mcp`, on behalf of an MCP client. The app refuses it while
    /// `[features] mcp` is off.
    Mcp {
        /// The name the client gave, printable and at most
        /// [`MAX_CLIENT_NAME`] bytes, for the app to say who asks.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        client: Option<String>,
    },
    /// `POST /api/control`, for a paired phone or computer. It grants
    /// nothing: the relay classified the command before it ran.
    Remote {
        /// The device's name, printable and at most [`MAX_CLIENT_NAME`] bytes.
        device: String,
    },
}

#[cfg(any(unix, test))]
fn printable(name: &str) -> bool {
    !name.is_empty() && name.len() <= MAX_CLIENT_NAME && !name.chars().any(char::is_control)
}

#[cfg(any(unix, test))]
impl Via {
    /// Whether the client name is one the app may show: short, non-empty,
    /// and without controls.
    pub(crate) fn is_valid(&self) -> bool {
        match self {
            Self::Mcp { client } => client.as_deref().is_none_or(printable),
            Self::Remote { device } => printable(device),
        }
    }
}

/// The `via` field of a request, borrowed as `&` or `&mut`: every family is
/// listed once, for both [`Request::via`] and [`Request::set_via`].
#[cfg(any(unix, test))]
macro_rules! relay {
    ($request:expr, $($borrow:tt)+) => {
        match $request {
            Request::Feedback(request) => $($borrow)+ request.via,
            Request::Open(open) => $($borrow)+ open.caller.via,
            Request::Reload(caller) | Request::Status(caller) => $($borrow)+ caller.via,
            Request::Notes(notes) => $($borrow)+ notes.caller.via,
            Request::App(call) => $($borrow)+ call.caller.via,
            Request::Window(call) => $($borrow)+ call.caller.via,
            Request::Ui(call) => $($borrow)+ call.caller.via,
            Request::Command(call) => $($borrow)+ call.caller.via,
            Request::Tab(call) => $($borrow)+ call.caller.via,
            Request::Work(call) => $($borrow)+ call.caller.via,
            Request::Host(call) => $($borrow)+ call.caller.via,
            Request::Settings(call) => $($borrow)+ call.caller.via,
            Request::Events(call) => $($borrow)+ call.caller.via,
            Request::Cleanup(call) => $($borrow)+ call.caller.via,
            Request::Claude(call) => $($borrow)+ call.caller.via,
            Request::Favorite(call) => $($borrow)+ call.caller.via,
            Request::Security(call) => $($borrow)+ call.caller.via,
            Request::Task(call) => $($borrow)+ call.caller.via,
        }
    };
}

#[cfg(any(unix, test))]
impl Request {
    /// What relayed the request, from its caller or, for feedback, itself.
    pub(crate) fn via(&self) -> Option<&Via> {
        relay!(self, &).as_ref()
    }

    /// Marks the request as relayed by `via`, or as direct.
    pub(crate) fn set_via(&mut self, via: Option<Via>) {
        *relay!(self, &mut) = via;
    }
}

#[cfg(test)]
mod tests;
