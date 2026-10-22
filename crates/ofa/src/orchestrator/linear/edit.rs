//! Changing an issue that exists: its title, description, and priority, a
//! comment on it, and archiving it. Each function is one bounded request
//! through the same client as `write`, so the key goes to api.linear.app
//! alone. Callers run them on a worker and ask the user first; nothing here
//! decides that. Archiving is Linear's own, which a user can undo there; no
//! issue is deleted for good.

use super::write::{data, refusal};
use super::{Error, agent, send};
use secrecy::SecretString;
use serde::Deserialize;
use serde_json::{Value, json};

/// The longest title Linear accepts, in characters.
pub(crate) const MAX_TITLE: usize = 255;
/// The longest description or comment kept, in characters.
pub(crate) const MAX_TEXT: usize = 10_000;

const UPDATE_MUTATION: &str = "mutation($id: String!, $input: IssueUpdateInput!) { \
    issueUpdate(id: $id, input: $input) { success } }";
const COMMENT_MUTATION: &str = "mutation($issueId: String!, $body: String!) { \
    commentCreate(input: { issueId: $issueId, body: $body }) { success } }";
const ARCHIVE_MUTATION: &str = "mutation($id: String!) { issueArchive(id: $id) { success } }";

/// What to change on an issue. A field left `None` is not touched.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct IssueEdit {
    pub(crate) title: Option<String>,
    pub(crate) description: Option<String>,
    /// Linear's own scale: 0 none, 1 urgent, 2 high, 3 medium, 4 low.
    pub(crate) priority: Option<u8>,
}

impl IssueEdit {
    /// The `input` of the mutation, after checking each field; nothing is
    /// sent when the edit is empty or a field is not one Linear takes.
    pub(crate) fn input(&self) -> Result<Value, Error> {
        let mut input = serde_json::Map::new();
        if let Some(title) = &self.title {
            let title = title.trim();
            if title.is_empty() {
                return Err(Error::Empty);
            }
            if title.chars().count() > MAX_TITLE {
                return Err(Error::TooLong("title"));
            }
            input.insert("title".into(), json!(title));
        }
        if let Some(description) = &self.description {
            if description.chars().count() > MAX_TEXT {
                return Err(Error::TooLong("description"));
            }
            input.insert("description".into(), json!(description.trim()));
        }
        if let Some(priority) = self.priority {
            if priority > 4 {
                return Err(Error::Priority(priority));
            }
            input.insert("priority".into(), json!(priority));
        }
        if input.is_empty() {
            return Err(Error::Empty);
        }
        Ok(Value::Object(input))
    }
}

/// Changes the issue with Linear id `issue_id` as `edit` says.
pub(crate) fn update_issue(
    key: &SecretString,
    issue_id: &str,
    edit: &IssueEdit,
) -> Result<(), Error> {
    let body = json!({
        "query": UPDATE_MUTATION,
        "variables": { "id": issue_id, "input": edit.input()? },
    });
    let (status, bytes) = send(&agent(), key, &body)?;
    refusal(status)?;
    parse_success(&bytes, status, "issueUpdate", "change the issue")
}

/// The text of a comment, checked: not blank and not past [`MAX_TEXT`].
pub(crate) fn comment_text(text: &str) -> Result<&str, Error> {
    let text = text.trim();
    if text.is_empty() {
        return Err(Error::Empty);
    }
    if text.chars().count() > MAX_TEXT {
        return Err(Error::TooLong("comment"));
    }
    Ok(text)
}

/// Adds a comment to the issue with Linear id `issue_id`.
pub(crate) fn add_comment(key: &SecretString, issue_id: &str, text: &str) -> Result<(), Error> {
    let body = json!({
        "query": COMMENT_MUTATION,
        "variables": { "issueId": issue_id, "body": comment_text(text)? },
    });
    let (status, bytes) = send(&agent(), key, &body)?;
    refusal(status)?;
    parse_success(&bytes, status, "commentCreate", "add the comment")
}

/// Archives the issue with Linear id `issue_id`.
pub(crate) fn archive_issue(key: &SecretString, issue_id: &str) -> Result<(), Error> {
    let body = json!({ "query": ARCHIVE_MUTATION, "variables": { "id": issue_id } });
    let (status, bytes) = send(&agent(), key, &body)?;
    refusal(status)?;
    parse_success(&bytes, status, "issueArchive", "archive the issue")
}

/// Whether the mutation named `field` reports `success`; `what` completes the
/// error when it does not.
pub(crate) fn parse_success(
    bytes: &[u8],
    status: u16,
    field: &str,
    what: &str,
) -> Result<(), Error> {
    #[derive(Deserialize)]
    struct Payload {
        success: bool,
    }
    let mut reply = data::<serde_json::Map<String, Value>>(bytes, status)?;
    let payload: Payload = reply
        .remove(field)
        .and_then(|value| serde_json::from_value(value).ok())
        .ok_or_else(|| Error::Graphql(format!("Linear did not {what}")))?;
    if payload.success {
        Ok(())
    } else {
        Err(Error::Graphql(format!("Linear did not {what}")))
    }
}
