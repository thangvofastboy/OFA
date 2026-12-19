//! `POST /api/pr/merge` and the merge fields of `GET /api/pr`.
//!
//! Merging is irreversible and outward, so it passes, in order: the device
//! token, `allow_merge = true` in `ofa-remote.toml` (off by default), one
//! merge in flight, the head commit the phone showed (a moved branch is
//! refused), GitHub's own mergeability and the repository's merge methods,
//! and the policy check the desktop's merge dialog uses. The phone's confirm
//! sheet, which names the pull request, the method and the head, stands in
//! for that dialog. Nothing retries it.
use super::{Api, Device, Request, Response, Value, error, json_response, parse_body, pr};

/// A Git object id: 40 hex digits for SHA-1, 64 for SHA-256.
fn valid_head(head: &str) -> bool {
    matches!(head.len(), 40 | 64) && head.bytes().all(|b| b.is_ascii_hexdigit())
}

impl Api {
    /// `/api/pr`, with whether this computer lets a phone merge.
    pub(super) fn pr_overview(&self) -> Response {
        match self.backend.pull_request() {
            Ok(mut value) => {
                if value.is_object() {
                    value["allow_merge"] = self.settings.allow_merge.into();
                }
                json_response(200, &value)
            }
            Err(failure) => super::failure_response(failure),
        }
    }

    pub(super) fn pr_merge(&self, request: &Request, device: &Device) -> Response {
        if !self.settings.allow_merge {
            return error(
                403,
                "merge_disabled",
                "Merging from a phone is off; set allow_merge = true in ofa-remote.toml",
            );
        }
        let usage = "Send {\"head\", \"method\"}";
        let Some(body) = parse_body(request) else {
            return error(400, "bad_request", usage);
        };
        let head = body
            .get("head")
            .and_then(Value::as_str)
            .filter(|head| valid_head(head));
        let method = body
            .get("method")
            .and_then(Value::as_str)
            .and_then(pr::parse_method);
        let (Some(head), Some(method)) = (head, method) else {
            return error(400, "bad_request", usage);
        };
        let Some(_held) = self.merging.take() else {
            return error(
                409,
                "merge_running",
                "A merge from a phone is already running",
            );
        };
        match self.backend.pr_merge(head, method, &device.name) {
            Ok(value) => json_response(200, &value),
            Err(failure) => super::pr_log::refused(failure),
        }
    }
}
