//! A new worktree from a paired device, as the New worktree dialog makes
//! one: from a workspace's repository, on a branch the caller names or one
//! Herdr names. It adds a checkout, which is easily removed, so it is behind
//! the terminal's gate like a rename, not a confirm.
use super::{
    Api, Instant, Request, Response, Value, bounded_id, error, failure_response, json_response,
    parse_body,
};

/// The longest branch name a device may send; Git allows longer, but a
/// branch typed on a phone is short.
pub(in crate::remote) const MAX_BRANCH: usize = 200;

impl Api {
    pub(super) fn new_worktree(&self, request: &Request, now: Instant) -> Response {
        if let Err(response) = self.terminal_gate(request, now) {
            return response;
        }
        let Some(body) = parse_body(request) else {
            return error(400, "bad_request", "Send {\"workspace_id\", \"branch\"?}");
        };
        let Some(workspace) = body.get("workspace_id").and_then(bounded_id) else {
            return error(400, "bad_request", "workspace_id must be a short id");
        };
        let branch = match body.get("branch") {
            None | Some(Value::Null) => String::new(),
            Some(Value::String(branch)) => branch.trim().to_owned(),
            Some(_) => return error(400, "bad_request", "branch must be text"),
        };
        if branch.len() > MAX_BRANCH {
            return error(400, "bad_request", "branch must be at most 200 bytes");
        }
        if !branch.is_empty() && crate::worktree::validate_branch(&branch).is_err() {
            return error(400, "bad_request", "branch is not a valid Git branch name");
        }
        match self.backend.new_worktree(&workspace, &branch) {
            Ok(value) => json_response(202, &value),
            Err(failure) => failure_response(failure),
        }
    }
}
