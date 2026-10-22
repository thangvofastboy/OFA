//! What OFA does on Linear beyond listing a team's open issues: search a
//! team's issues, read its workflow states, create an issue, and change an
//! issue's state. Each function is one bounded request through the reader's
//! HTTP client, so the key goes to api.linear.app alone. Callers run them on
//! a worker, and ask the user before any write (`orchestrator::linear` never
//! decides that itself).

use super::super::{Item, SourceKey};
use super::{Error, Failure, Nodes, agent, parse, send};
use secrecy::SecretString;
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, json};

/// Issues one search returns at most.
const SEARCH_LIMIT: u32 = 50;
/// The fields of an issue the list shows, as the listing's own query reads them.
const NODE_FIELDS: &str = "identifier title description url priority createdAt updatedAt \
    state { type } labels { nodes { name } } creator { name } parent { identifier } \
    inverseRelations(first: 20) { nodes { type issue { identifier } } }";
const TEAM_QUERY: &str = "query($team: String!) { teams(filter: { key: { eq: $team } }) { nodes { id states { nodes { id name type position } } } } }";
const CREATE_MUTATION: &str = "mutation($teamId: String!, $title: String!, $description: String) { \
    issueCreate(input: { teamId: $teamId, title: $title, description: $description }) { \
    success issue { identifier url } } }";
const STATE_MUTATION: &str = "mutation($id: String!, $stateId: String!) { \
    issueUpdate(id: $id, input: { stateId: $stateId }) { success } }";

/// One state of a team's workflow. `kind` is Linear's `type`, such as
/// `started` or `completed`; names differ from team to team.
#[derive(Clone, Debug, Deserialize, PartialEq)]
pub(crate) struct WorkflowState {
    pub(crate) id: String,
    pub(crate) name: String,
    #[serde(rename = "type")]
    pub(crate) kind: String,
    /// Linear's order of the state in the workflow, so the earliest state of a
    /// kind is the one chosen: `In Progress` before `In Review`.
    #[serde(default)]
    pub(crate) position: f64,
}

/// A team by its Linear id, with the states an issue of it can be in.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Team {
    pub(crate) id: String,
    pub(crate) states: Vec<WorkflowState>,
}

/// An issue Linear has just made.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub(crate) struct Created {
    pub(crate) identifier: String,
    pub(crate) url: String,
}

/// The request body of a search: the team's issues whose title or description
/// contains `text`, closed ones only when `include_closed`.
pub(crate) fn search_body(team: &str, text: &str, include_closed: bool) -> Value {
    let open_only = if include_closed {
        ""
    } else {
        ", state: { type: { nin: [\"completed\", \"canceled\"] } }"
    };
    let query = format!(
        "query($team: String!, $text: String!) {{ issues(first: {SEARCH_LIMIT}, orderBy: updatedAt, \
         filter: {{ team: {{ key: {{ eq: $team }} }}{open_only}, or: [ \
         {{ title: {{ containsIgnoreCase: $text }} }}, \
         {{ description: {{ containsIgnoreCase: $text }} }} ] }}) {{ \
         pageInfo {{ hasNextPage endCursor }} nodes {{ {NODE_FIELDS} }} }} }}"
    );
    json!({ "query": query, "variables": { "team": team, "text": text } })
}

/// Issues of `source`'s team matching `text`; closed ones too for "find related".
pub(crate) fn search(
    key: &SecretString,
    source: &SourceKey,
    text: &str,
    include_closed: bool,
) -> Result<Vec<Item>, Error> {
    let body = search_body(&source.repository, text, include_closed);
    let (status, bytes) = send(&agent(), key, &body)?;
    refusal(status)?;
    Ok(parse(&bytes, status)?
        .nodes
        .into_iter()
        .map(|node| node.into_item(source))
        .collect())
}

/// The team with Linear's key `team_key`, and its workflow states.
pub(crate) fn team(key: &SecretString, team_key: &str) -> Result<Team, Error> {
    let body = json!({ "query": TEAM_QUERY, "variables": { "team": team_key } });
    let (status, bytes) = send(&agent(), key, &body)?;
    refusal(status)?;
    parse_team(&bytes, status, team_key)
}

/// The id Linear gives the issue named `identifier` (such as `ENG-12`),
/// which is what a change to it is made with.
pub(crate) fn issue_id(key: &SecretString, identifier: &str) -> Result<String, Error> {
    #[derive(Deserialize)]
    struct Reply {
        issue: Option<Found>,
    }
    #[derive(Deserialize)]
    struct Found {
        id: String,
    }
    let body = json!({
        "query": "query($id: String!) { issue(id: $id) { id } }",
        "variables": { "id": identifier },
    });
    let (status, bytes) = send(&agent(), key, &body)?;
    refusal(status)?;
    data::<Reply>(&bytes, status)?
        .issue
        .map(|found| found.id)
        .ok_or_else(|| Error::UnknownIssue(identifier.to_owned()))
}

/// The state of `kind`, never one chosen by name, which differs between teams.
pub(crate) fn state_of_kind<'a>(
    states: &'a [WorkflowState],
    kind: &str,
) -> Result<&'a WorkflowState, Error> {
    states
        .iter()
        .filter(|state| state.kind == kind)
        .min_by(|a, b| a.position.total_cmp(&b.position))
        .ok_or_else(|| Error::NoWorkflowState(kind.to_owned()))
}

/// Makes an issue in the team with Linear id `team_id`. A blank title is
/// refused before any request.
pub(crate) fn create_issue(
    key: &SecretString,
    team_id: &str,
    title: &str,
    description: Option<&str>,
) -> Result<Created, Error> {
    let title = title.trim();
    if title.is_empty() {
        return Err(Error::Empty);
    }
    let description = description.map(str::trim).filter(|text| !text.is_empty());
    let body = json!({
        "query": CREATE_MUTATION,
        "variables": { "teamId": team_id, "title": title, "description": description },
    });
    let (status, bytes) = send(&agent(), key, &body)?;
    refusal(status)?;
    parse_created(&bytes, status)
}

/// Puts the issue with Linear id `issue_id` in the state with id `state_id`.
pub(crate) fn set_state(key: &SecretString, issue_id: &str, state_id: &str) -> Result<(), Error> {
    let body = json!({
        "query": STATE_MUTATION,
        "variables": { "id": issue_id, "stateId": state_id },
    });
    let (status, bytes) = send(&agent(), key, &body)?;
    refusal(status)?;
    parse_changed(&bytes, status)
}

pub(super) fn refusal(status: u16) -> Result<(), Error> {
    match status {
        401 | 403 => Err(Error::Authentication),
        429 => Err(Error::RateLimit),
        _ => Ok(()),
    }
}

/// The `data` of an answer, or why Linear gave none.
pub(super) fn data<T: DeserializeOwned>(bytes: &[u8], status: u16) -> Result<T, Error> {
    #[derive(Deserialize)]
    struct Envelope<T> {
        data: Option<T>,
        errors: Option<Vec<Failure>>,
    }
    let reply: Envelope<T> = serde_json::from_slice(bytes).map_err(|error| match status {
        200 => Error::Json(error),
        status => Error::Status(status),
    })?;
    if let Some(error) = reply.errors.and_then(|errors| errors.into_iter().next()) {
        return Err(Error::Graphql(error.message.chars().take(200).collect()));
    }
    reply.data.ok_or(Error::Status(status))
}

pub(crate) fn parse_team(bytes: &[u8], status: u16, team_key: &str) -> Result<Team, Error> {
    #[derive(Deserialize)]
    struct Teams {
        teams: Nodes<RawTeam>,
    }
    #[derive(Deserialize)]
    struct RawTeam {
        id: String,
        states: Nodes<WorkflowState>,
    }
    let found = data::<Teams>(bytes, status)?
        .teams
        .nodes
        .into_iter()
        .next()
        .ok_or_else(|| Error::UnknownTeam(team_key.to_owned()))?;
    Ok(Team {
        id: found.id,
        states: found.states.nodes,
    })
}

pub(crate) fn parse_created(bytes: &[u8], status: u16) -> Result<Created, Error> {
    #[derive(Deserialize)]
    struct Reply {
        #[serde(rename = "issueCreate")]
        issue_create: Payload,
    }
    #[derive(Deserialize)]
    struct Payload {
        success: bool,
        issue: Option<Created>,
    }
    let payload = data::<Reply>(bytes, status)?.issue_create;
    match payload.issue {
        Some(issue) if payload.success => Ok(issue),
        _ => Err(Error::Graphql("Linear did not create the issue".into())),
    }
}

pub(crate) fn parse_changed(bytes: &[u8], status: u16) -> Result<(), Error> {
    #[derive(Deserialize)]
    struct Reply {
        #[serde(rename = "issueUpdate")]
        issue_update: Payload,
    }
    #[derive(Deserialize)]
    struct Payload {
        success: bool,
    }
    if data::<Reply>(bytes, status)?.issue_update.success {
        Ok(())
    } else {
        Err(Error::Graphql("Linear did not change the state".into()))
    }
}
