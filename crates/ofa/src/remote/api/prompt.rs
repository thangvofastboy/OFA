//! Phone routes for reading and answering a terminal prompt (`GET`/`POST /api/agents/<pane>/prompt`).

use super::{
    Api, Instant, MAX_BODY, MAX_PANE_ID, Method, Request, Response, error, failure_response,
    json_response,
};
use crate::agent_prompt::Choose;
use serde_json::json;

fn valid_pane_id(pane_id: &str) -> bool {
    !pane_id.is_empty()
        && pane_id.len() <= MAX_PANE_ID
        && pane_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.'))
}

impl Api {
    pub(super) fn prompt(&self, request: &Request, pane: &str, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        if !valid_pane_id(pane) {
            return error(400, "bad_request", "The pane id is not one Herdr makes");
        }
        match request.method {
            Method::Get => match self.backend.prompt(pane) {
                Ok(prompt) => json_response(200, &json!({ "prompt": prompt })),
                Err(failure) => failure_response(failure),
            },
            Method::Post => {
                if request.body.is_empty() || request.body.len() > MAX_BODY {
                    return error(
                        400,
                        "bad_request",
                        "Send {\"question\", \"number\", \"label\"}",
                    );
                }
                let Ok(choose) = serde_json::from_slice::<Choose>(&request.body) else {
                    return error(
                        400,
                        "bad_request",
                        "Send {\"question\", \"number\", \"label\"}",
                    );
                };
                match self.backend.answer_prompt(pane, choose) {
                    Ok(value) => json_response(200, &value),
                    Err(failure) => failure_response(failure),
                }
            }
        }
    }
}
