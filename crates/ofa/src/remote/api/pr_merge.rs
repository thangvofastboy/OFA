//! Phone route for merging the focused PR (`POST /api/pr/merge`), gated by
//! `allow_merge = true` in `ofa-remote.toml` and pinned to `head` OID.

use super::{Api, MAX_BODY, error, failure_response, json_response};
use crate::remote::http::{Request, Response};
use serde::Deserialize;
use std::sync::atomic::{AtomicBool, Ordering};

pub(super) const PR_MERGE_PATH: &str = "/api/pr/merge";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct MergeBody {
    head: String,
    method: String,
}

struct MergeGuard<'a>(&'a AtomicBool);

impl Drop for MergeGuard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

fn valid_oid(oid: &str) -> bool {
    (40..=64).contains(&oid.len()) && oid.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Api {
    pub(super) fn pr_merge(&self, request: &Request, device: &str) -> Response {
        if !self.settings.allow_merge {
            return error(
                403,
                "merge_disabled",
                "Merging from a phone is off; set allow_merge = true in ofa-remote.toml",
            );
        }
        if request.body.is_empty() || request.body.len() > MAX_BODY {
            return error(400, "bad_request", "Send {\"head\", \"method\"}");
        }
        let Ok(body) = serde_json::from_slice::<MergeBody>(&request.body) else {
            return error(400, "bad_request", "Send {\"head\", \"method\"}");
        };
        if !valid_oid(&body.head) {
            return error(400, "bad_request", "Invalid head commit id");
        }
        if !matches!(body.method.as_str(), "merge" | "squash" | "rebase") {
            return error(
                400,
                "bad_request",
                "method must be merge, squash, or rebase",
            );
        }
        if self
            .merging
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return error(409, "busy", "A merge is already in progress");
        }
        let _guard = MergeGuard(&self.merging);
        match self.backend.pr_merge(&body.head, &body.method, device) {
            Ok(value) => json_response(200, &value),
            Err(failure) => failure_response(failure),
        }
    }
}
