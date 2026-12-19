//! A Linear team's open issues, read through Linear's GraphQL API.
//!
//! The key comes from `LINEAR_API_KEY` alone and goes to api.linear.app alone,
//! over HTTPS. The listing is never written to the database agent-launcher
//! shares, which has no Linear rows: it is kept in memory and read again on
//! each sync. `native_id` and `identifier` are Linear's, such as `ENG-12`.

use super::{Item, ItemKey, LinearMeta, SourceKey};
use chrono::{DateTime, Utc};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use std::{io::Read, time::Duration};
use zeroize::Zeroizing;

mod ai;
mod edit;
pub(crate) mod filter;
mod write;

#[cfg(test)]
pub(crate) use ai::{ARGS, parse_draft, parse_related, run};
pub(crate) use ai::{
    Consent, Error as AiError, IssueDraft, analyze, ask, available, brief, draft_comment,
    draft_issue, related,
};

pub(crate) use edit::{IssueEdit, add_comment, archive_issue, update_issue};
#[cfg(test)]
pub(crate) use edit::{MAX_TEXT, MAX_TITLE, comment_text, parse_success};
pub(crate) use write::{create_issue, issue_id, search, set_state, state_of_kind, team};
#[cfg(test)]
pub(crate) use write::{parse_changed, parse_created, parse_team, search_body};

const ENDPOINT: &str = "https://api.linear.app/graphql";
pub(super) const MAX_OPEN: usize = 2_000;
const TIMEOUT: Duration = Duration::from_secs(30);
const LIMIT: u64 = 4 * 1024 * 1024;
const KEY_VARIABLE: &str = "LINEAR_API_KEY";
const QUERY: &str = "query($filter: IssueFilter!, $after: String) { \
    issues(first: 100, after: $after, orderBy: updatedAt, filter: $filter) { \
    pageInfo { hasNextPage endCursor } \
    nodes { identifier title description url priority createdAt updatedAt \
    state { name type } assignee { name } project { name } team { key } \
    labels { nodes { name } } creator { name } parent { identifier } \
    inverseRelations(first: 20) { nodes { type issue { identifier } } } } } }";
const TEAMS_QUERY: &str = "query { teams(first: 50) { nodes { id key name } } }";

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct TeamSummary {
    pub(crate) id: String,
    pub(crate) key: String,
    pub(crate) name: String,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Linear refused the key; replace LINEAR_API_KEY")]
    Authentication,
    #[error("the issue title is empty")]
    Empty,
    #[error("Linear answered with an error: {0}")]
    Graphql(String),
    #[error("Linear's answer is not the expected JSON: {0}")]
    Json(#[source] serde_json::Error),
    #[error("Linear needs an API key: save one in Settings or set LINEAR_API_KEY")]
    MissingKey,
    #[error("this team has no workflow state of kind {0}")]
    NoWorkflowState(String),
    #[error("Linear could not be reached: {0}")]
    Network(#[source] Box<ureq::Error>),
    #[error("the priority {0} is not one Linear has; use 0 to 4")]
    Priority(u8),
    #[error("Linear's rate limit was reached; it is read again later")]
    RateLimit,
    #[error("Linear's answer could not be read: {0}")]
    Read(#[source] std::io::Error),
    #[error("Linear's answer exceeded the size limit")]
    Size,
    #[error("Linear request failed (HTTP {0})")]
    Status(u16),
    #[error("the {0} is too long for Linear")]
    TooLong(&'static str),
    #[error("LINEAR_API_KEY is not one an HTTP header can carry")]
    Token,
    #[error("Linear has no issue {0}")]
    UnknownIssue(String),
    #[error("Linear has no team with the key {0}")]
    UnknownTeam(String),
}

impl Error {
    /// A failure only the user can fix.
    pub(crate) fn needs_user(&self) -> bool {
        matches!(self, Self::Authentication | Self::MissingKey | Self::Token)
    }
}

pub(crate) struct Listing {
    pub(crate) items: Vec<Item>,
    pub(crate) complete: bool,
}

/// The key to use: `LINEAR_API_KEY` when set and shaped like one, else the key
/// saved in the keyring. `stored` runs only when the environment gave none,
/// so a set variable never touches the keyring. Blocks the first time on
/// Unix (login environment) and on the keyring: call it from a worker.
pub(crate) fn current_key(stored: impl FnOnce() -> Option<SecretString>) -> Option<SecretString> {
    let env = crate::login_env::var(KEY_VARIABLE).and_then(|value| value.into_string().ok());
    let env_is_usable = env.as_deref().map(str::trim).and_then(valid).is_some();
    resolve_key_from(env, if env_is_usable { None } else { stored() })
}

/// The environment key when it is valid after trimming, else the stored one.
pub(crate) fn resolve_key_from(
    env: Option<String>,
    stored: Option<SecretString>,
) -> Option<SecretString> {
    env.as_deref().map(str::trim).and_then(valid).or(stored)
}

/// A key is a short run of visible ASCII; anything else would corrupt the
/// header or is not a key at all.
pub(crate) fn valid(value: &str) -> Option<SecretString> {
    (!value.is_empty() && value.len() <= 256 && value.bytes().all(|b| b.is_ascii_graphic()))
        .then(|| value.into())
}

/// Lists accessible teams for a Linear API key.
pub(crate) fn list_teams(key: Option<&SecretString>) -> Result<Vec<TeamSummary>, Error> {
    let key = key.ok_or(Error::MissingKey)?;
    let agent = agent();
    let body = serde_json::json!({ "query": TEAMS_QUERY });
    let (status, bytes) = send(&agent, key, &body)?;
    match status {
        401 | 403 => Err(Error::Authentication),
        429 => Err(Error::RateLimit),
        _ => parse_teams(&bytes, status),
    }
}

pub(super) fn parse_teams(bytes: &[u8], status: u16) -> Result<Vec<TeamSummary>, Error> {
    #[derive(Deserialize)]
    struct TeamsReply {
        data: Option<TeamsData>,
        errors: Option<Vec<Failure>>,
    }
    #[derive(Deserialize)]
    struct TeamsData {
        teams: Nodes<TeamSummary>,
    }
    let reply: TeamsReply = serde_json::from_slice(bytes).map_err(|error| match status {
        200 => Error::Json(error),
        status => Error::Status(status),
    })?;
    if let Some(error) = reply.errors.and_then(|errors| errors.into_iter().next()) {
        return Err(Error::Graphql(error.message.chars().take(200).collect()));
    }
    reply
        .data
        .map(|data| data.teams.nodes)
        .ok_or(Error::Status(status))
}

/// Lists `source`'s team's open issues as `key`.
pub(crate) fn sync(
    source: &SourceKey,
    key: Option<&SecretString>,
    cancelled: &impl Fn() -> bool,
) -> super::Result<Listing> {
    let key = key.ok_or(Error::MissingKey)?;
    let agent = agent();
    let mut fetch = |after: Option<String>| {
        if cancelled() {
            return Err(super::Error::Cancelled);
        }
        Ok(fetch_page(&agent, key, &source.repository, after)?)
    };
    full(source, &mut fetch)
}

/// Reads pages by cursor until Linear has no more, or [`MAX_OPEN`] issues.
pub(super) fn full(
    source: &SourceKey,
    fetch: &mut impl FnMut(Option<String>) -> super::Result<Issues>,
) -> super::Result<Listing> {
    let mut items = Vec::new();
    let mut after = None;
    let mut complete = true;
    loop {
        let page = fetch(after)?;
        items.extend(page.nodes.into_iter().map(|node| node.into_item(source)));
        match page.page_info {
            PageInfo {
                has_next_page: true,
                end_cursor: Some(cursor),
            } => after = Some(cursor),
            _ => break,
        }
        if items.len() >= MAX_OPEN {
            complete = false;
            break;
        }
    }
    Ok(Listing { items, complete })
}

/// The HTTP client every Linear request uses: bounded time, no redirects (the
/// key must reach api.linear.app alone), and statuses read by the caller.
fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into()
}

fn fetch_page(
    agent: &ureq::Agent,
    key: &SecretString,
    team: &str,
    after: Option<String>,
) -> Result<Issues, Error> {
    let body = serde_json::json!({
        "query": QUERY,
        "variables": {
            "filter": filter::issue_filter(team, &filter::current()),
            "after": after,
        },
    });
    let (status, bytes) = send(agent, key, &body)?;
    match status {
        401 | 403 => Err(Error::Authentication),
        429 => Err(Error::RateLimit),
        _ => parse(&bytes, status),
    }
}

/// Posts one GraphQL request and reads the answer within [`LIMIT`].
fn send(
    agent: &ureq::Agent,
    key: &SecretString,
    body: &serde_json::Value,
) -> Result<(u16, Vec<u8>), Error> {
    let mut reply = agent
        .post(ENDPOINT)
        .header("User-Agent", "Herdr-GPUI")
        .header("Authorization", authorization(key)?)
        .content_type("application/json")
        .send(body.to_string().into_bytes())
        .map_err(|error| Error::Network(Box::new(error)))?;
    let status = reply.status().as_u16();
    let mut bytes = Vec::new();
    reply
        .body_mut()
        .as_reader()
        .take(LIMIT + 1)
        .read_to_end(&mut bytes)
        .map_err(Error::Read)?;
    if bytes.len() as u64 > LIMIT {
        return Err(Error::Size);
    }
    Ok((status, bytes))
}

/// An OAuth token needs `Bearer`; a personal key is sent as it is.
pub(super) fn authorization(key: &SecretString) -> Result<ureq::http::HeaderValue, Error> {
    let secret = key.expose_secret();
    let text = Zeroizing::new(if secret.starts_with("lin_oauth_") {
        format!("Bearer {secret}")
    } else {
        secret.to_owned()
    });
    let mut header = ureq::http::HeaderValue::from_str(&text).map_err(|_| Error::Token)?;
    header.set_sensitive(true);
    Ok(header)
}

/// The issues page in `bytes`, or why Linear gave none.
pub(super) fn parse(bytes: &[u8], status: u16) -> Result<Issues, Error> {
    let reply: Reply = serde_json::from_slice(bytes).map_err(|error| match status {
        200 => Error::Json(error),
        status => Error::Status(status),
    })?;
    if let Some(error) = reply.errors.and_then(|errors| errors.into_iter().next()) {
        return Err(Error::Graphql(error.message.chars().take(200).collect()));
    }
    reply
        .data
        .map(|data| data.issues)
        .ok_or(Error::Status(status))
}

#[derive(Deserialize)]
struct Reply {
    data: Option<Data>,
    errors: Option<Vec<Failure>>,
}

#[derive(Deserialize)]
struct Failure {
    message: String,
}

#[derive(Deserialize)]
struct Data {
    issues: Issues,
}

#[derive(Deserialize)]
pub(super) struct Issues {
    #[serde(rename = "pageInfo")]
    page_info: PageInfo,
    nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct PageInfo {
    #[serde(rename = "hasNextPage")]
    has_next_page: bool,
    #[serde(rename = "endCursor")]
    end_cursor: Option<String>,
}

#[derive(Deserialize)]
struct Nodes<T> {
    nodes: Vec<T>,
}

#[derive(Deserialize)]
struct Named {
    name: String,
}

#[derive(Deserialize)]
struct Identified {
    identifier: String,
}

#[derive(Deserialize)]
struct Keyed {
    key: String,
}

#[derive(Deserialize)]
struct State {
    #[serde(default)]
    name: Option<String>,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct Relation {
    #[serde(rename = "type")]
    kind: String,
    issue: Identified,
}

#[derive(Deserialize)]
struct Node {
    identifier: String,
    title: String,
    description: Option<String>,
    url: String,
    priority: Option<u8>,
    #[serde(rename = "createdAt")]
    created_at: DateTime<Utc>,
    #[serde(rename = "updatedAt")]
    updated_at: DateTime<Utc>,
    state: State,
    #[serde(default)]
    assignee: Option<Named>,
    #[serde(default)]
    project: Option<Named>,
    #[serde(default)]
    team: Option<Keyed>,
    labels: Nodes<Named>,
    creator: Option<Named>,
    parent: Option<Identified>,
    #[serde(rename = "inverseRelations")]
    inverse_relations: Nodes<Relation>,
}

impl Node {
    fn into_item(self, source: &SourceKey) -> Item {
        Item {
            key: ItemKey {
                source: source.clone(),
                native_id: self.identifier.clone(),
            },
            identifier: self.identifier,
            title: self.title,
            description: self.description.filter(|body| !body.is_empty()),
            // The list reads `open`, `in_progress` and `closed`.
            state: match self.state.kind.as_str() {
                "started" => "in_progress",
                "completed" | "canceled" => "closed",
                _ => "open",
            }
            .to_owned(),
            url: Some(self.url),
            author: self.creator.map(|person| person.name),
            labels: self
                .labels
                .nodes
                .into_iter()
                .map(|label| label.name)
                .collect(),
            parent_id: self.parent.map(|parent| parent.identifier),
            blocked_by: self
                .inverse_relations
                .nodes
                .into_iter()
                .filter(|relation| relation.kind == "blocks")
                .map(|relation| relation.issue.identifier)
                .collect(),
            // Linear's 1 is urgent and 0 none; the list's P0 is most urgent.
            priority: self.priority.filter(|p| *p > 0).map(|p| i64::from(p) - 1),
            created_at: Some(self.created_at),
            updated_at: Some(self.updated_at),
            pull_request: None,
            activity: None,
            linear: Some(LinearMeta {
                assignee: self.assignee.map(|person| person.name),
                project: self.project.map(|project| project.name),
                state_name: self.state.name,
                team_key: self
                    .team
                    .map(|team| team.key)
                    .or_else(|| Some(source.repository.clone())),
            }),
        }
    }
}
