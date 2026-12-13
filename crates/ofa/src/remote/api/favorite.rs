//! Starring an agent from the phone. Favorites live on this computer
//! (`agent_favorites`), so the call needs the device token only: a star
//! reads and types nothing.
use super::{
    Api, Request, Response, Value, bounded_id, error, failure_response, json_response,
    pane::optional_host_id, parse_body,
};
use serde_json::json;

impl Api {
    pub(super) fn favorite(&self, request: &Request) -> Response {
        let Some(body) = parse_body(request) else {
            return error(400, "bad_request", "Send {\"pane_id\", \"favorite\"}");
        };
        let Some(pane) = body.get("pane_id").and_then(bounded_id) else {
            return error(400, "bad_request", "pane_id must be a short id");
        };
        let Some(favorite) = body.get("favorite").and_then(Value::as_bool) else {
            return error(400, "bad_request", "favorite must be true or false");
        };
        let host = match optional_host_id(&body) {
            Ok(host) => host,
            Err(response) => return response,
        };
        match self.backend.favorite_on(&pane, favorite, host.as_deref()) {
            Ok(true) => json_response(200, &json!({})),
            Ok(false) => error(404, "no_agent", "No agent runs in that pane"),
            Err(failure) => failure_response(failure),
        }
    }
}
