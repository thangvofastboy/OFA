// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86:
// crates/sheprd-remote-control/src/web/github.rs.
// Changes: the check is named by its place in `/api/pr`'s list, in the path; the token and the
// job id never leave the computer; one read at a time.
//! `GET /api/pr/log/<index>`: the end of a failed GitHub Actions check's log,
//! up to its last error. The phone names check `index` of the list `/api/pr`
//! sent it, never a job or a URL, so it cannot make OFA read anything but a
//! job of the focused pull request's own repository. A CI log of a private
//! repository can hold as much as a diff, so the terminal's gate applies, as
//! it does to `/api/changes`. The read blocks on GitHub for up to 20 seconds
//! on this HTTP thread, never the UI thread.
use super::{Api, Instant, Method, Request, Response, error, failure_response, json_response, pr};
use std::sync::atomic::{AtomicBool, Ordering};

/// The largest place in the list a phone may ask for; the list holds fewer.
const MAX_INDEX: usize = 999;

/// One call of a kind at a time: a second is refused rather than queued.
#[derive(Debug, Default)]
pub(in crate::remote) struct Once(AtomicBool);

impl Once {
    pub(in crate::remote) fn take(&self) -> Option<Held<'_>> {
        (!self.0.swap(true, Ordering::AcqRel)).then_some(Held(&self.0))
    }
}

/// The call in flight; dropping it lets the next one in.
pub(in crate::remote) struct Held<'a>(&'a AtomicBool);

impl Drop for Held<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// The answer to a failed log read or merge.
pub(super) fn refused(failure: pr::Error) -> Response {
    let message: String = failure
        .to_string()
        .chars()
        .take(super::MAX_MESSAGE)
        .collect();
    match failure {
        pr::Error::App(failure) => failure_response(failure),
        pr::Error::Denied(_) => error(403, "policy", &message),
        pr::Error::GitHub(_) => error(502, "github", &message),
        pr::Error::HeadMoved => error(409, "head_moved", &message),
        pr::Error::MethodNotAllowed => error(422, "method_not_allowed", &message),
        pr::Error::NoLog | pr::Error::NoPullRequest => error(404, "not_found", &message),
        pr::Error::NotFollowed => error(409, "not_followed", &message),
        pr::Error::NotMergeable { reason } => json_response(
            422,
            &serde_json::json!({ "error": "not_mergeable", "reason": reason, "message": message }),
        ),
    }
}

impl Api {
    pub(super) fn pr_log(&self, request: &Request, index: &str, now: Instant) -> Response {
        if request.method != Method::Get {
            return error(405, "method", "Use GET");
        }
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        // Digits only: `parse` would also take a sign.
        let index = Some(index)
            .filter(|text| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()))
            .and_then(|text| text.parse::<usize>().ok())
            .filter(|index| *index <= MAX_INDEX);
        let Some(index) = index else {
            return error(400, "bad_request", "Name a check by its place in the list");
        };
        let Some(_held) = self.log_reading.take() else {
            return error(503, "busy", "A log is already being read; try again");
        };
        match self.backend.pr_log(index) {
            Ok(value) => json_response(200, &value),
            Err(failure) => refused(failure),
        }
    }
}
