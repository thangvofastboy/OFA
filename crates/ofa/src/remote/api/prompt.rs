// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-remote-control/src/web/prompt.rs.
// Changes: read from the computer's window and answered through its connection, not the daemon's
// JSON API; only the focused pane; the terminal gate applies.

//! The question a terminal agent waits on, as a phone shows it:
//! `GET /api/agents/<pane>/prompt` reads it, `POST` answers it with one of
//! its choices. It is the terminal's content and drives its keys, so the
//! terminal's gate applies to both. An answer names the whole question it
//! was shown and its choice; the app reads the screen again before pressing
//! anything, so a question that changed meanwhile is refused with 409.

use super::{
    Api, Instant, Method, Request, Response, error, failure_response, json_response,
    pane::herdr_pane_id, parse_body,
};
use crate::agent_prompt::Choose;
use serde_json::json;

impl Api {
    pub(super) fn prompt(&self, request: &Request, pane: &str, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        if !herdr_pane_id(pane) {
            return error(400, "bad_request", "The pane id is not one Herdr makes");
        }
        let answered = match request.method {
            Method::Get => self
                .backend
                .prompt(pane)
                .map(|prompt| json!({ "prompt": prompt })),
            Method::Post => {
                // The body is already bounded by the server's request limit.
                let Some(choose) = parse_body(request)
                    .and_then(|body| serde_json::from_value::<Choose>(body).ok())
                else {
                    return error(
                        400,
                        "bad_request",
                        "Send {\"question\", \"number\", \"label\"}, and \"text\" for words",
                    );
                };
                self.backend.choose(pane, choose)
            }
        };
        match answered {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }
}
