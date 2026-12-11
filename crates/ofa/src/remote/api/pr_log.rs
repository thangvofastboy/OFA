//! Phone route for reading the tail of a failed GitHub Actions check log (`GET /api/pr/checks/<index>/log`).

use super::{Api, error, failure_response, json_response};
use crate::remote::http::{Method, Request, Response};

const MAX_CHECKS: usize = 50;

impl Api {
    pub(super) fn pr_log(&self, request: &Request, index: &str) -> Response {
        if request.method != Method::Get {
            return error(405, "method", "Use GET");
        }
        let Ok(index) = index.parse::<usize>() else {
            return error(400, "bad_request", "Invalid check index");
        };
        if index >= MAX_CHECKS {
            return error(404, "not_found", "Check index out of range");
        }
        match self.backend.pr_log(index) {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }
}
