//! Phone route for toggling an agent's favorite status (`POST /api/agents/favorite`).

use super::{Api, MAX_PANE_ID, error, failure_response, json_response};
use crate::remote::http::{Request, Response};
use serde::Deserialize;

pub(super) const FAVORITE_PATH: &str = "/api/agents/favorite";
const MAX_BODY: usize = 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FavoriteBody {
    pane_id: String,
    favorite: bool,
}

fn valid_pane_id(pane_id: &str) -> bool {
    !pane_id.is_empty()
        && pane_id.len() <= MAX_PANE_ID
        && pane_id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.'))
}

impl Api {
    pub(super) fn favorite(&self, request: &Request) -> Response {
        if request.body.is_empty() || request.body.len() > MAX_BODY {
            return error(400, "bad_request", "Send {\"pane_id\", \"favorite\"}");
        }
        let Ok(body) = serde_json::from_slice::<FavoriteBody>(&request.body) else {
            return error(400, "bad_request", "Send {\"pane_id\", \"favorite\"}");
        };
        if !valid_pane_id(&body.pane_id) {
            return error(400, "bad_request", "Invalid pane_id");
        }
        match self.backend.favorite(&body.pane_id, body.favorite) {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }
}
