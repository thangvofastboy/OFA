//! A Jira Cloud project's open issues, read through Jira's REST API v3.
//!
//! The site comes from `JIRA_URL` (an https address), the account from
//! `JIRA_EMAIL` and `JIRA_API_TOKEN`; the token goes to that site alone,
//! over HTTPS. Like Linear's, the listing is never written to the database
//! agent-launcher shares: it is kept in memory and read again on each sync.
//! `native_id` and `identifier` are Jira's, such as `ENG-12`.

use super::{Item, ItemKey, SourceKey};
use chrono::{DateTime, Utc};
use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;
use std::{io::Read, time::Duration};
use zeroize::Zeroizing;

pub(super) const MAX_OPEN: usize = 2_000;
const TIMEOUT: Duration = Duration::from_secs(30);
const LIMIT: u64 = 4 * 1024 * 1024;
const FIELDS: &str =
    "summary,description,status,labels,creator,priority,created,updated,parent,issuelinks";
/// The longest description kept, in characters.
const MAX_DESCRIPTION: usize = 32 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Jira refused the account; replace JIRA_EMAIL and JIRA_API_TOKEN")]
    Authentication,
    #[error("JIRA_URL must be an https site address such as https://acme.atlassian.net")]
    BadUrl,
    #[error("Jira's answer is not the expected JSON: {0}")]
    Json(#[source] serde_json::Error),
    #[error("Jira is read only with an account: set JIRA_URL, JIRA_EMAIL and JIRA_API_TOKEN")]
    MissingAccount,
    #[error("Jira could not be reached: {0}")]
    Network(#[source] Box<ureq::Error>),
    #[error("Jira's rate limit was reached; it is read again later")]
    RateLimit,
    #[error("Jira's answer could not be read: {0}")]
    Read(#[source] std::io::Error),
    #[error("Jira's answer exceeded the size limit")]
    Size,
    #[error("Jira request failed (HTTP {0})")]
    Status(u16),
    #[error("The Jira account is not one an HTTP header can carry")]
    Token,
}

impl Error {
    /// A failure only the user can fix.
    pub(crate) fn needs_user(&self) -> bool {
        matches!(
            self,
            Self::Authentication | Self::BadUrl | Self::MissingAccount | Self::Token
        )
    }
}

pub(crate) struct Listing {
    pub(crate) items: Vec<Item>,
    pub(crate) complete: bool,
}

/// Who reads Jira, and where.
pub(crate) struct Account {
    host: String,
    email: String,
    token: SecretString,
}

impl Account {
    pub(crate) fn host(&self) -> &str {
        &self.host
    }
}

/// The site host named by `JIRA_URL`, so the source can be listed before the
/// account is complete. Blocks the first time on Unix.
pub(crate) fn site() -> Option<String> {
    site_host(crate::login_env::var("JIRA_URL")?.to_str()?)
}

/// The account, when all three variables are set and shaped right.
pub(crate) fn account() -> Option<Account> {
    let var = |name: &str| crate::login_env::var(name)?.into_string().ok();
    let host = site_host(&var("JIRA_URL")?)?;
    let email = var("JIRA_EMAIL")?.trim().to_owned();
    let token = var("JIRA_API_TOKEN")?.trim().to_owned();
    let visible = |value: &str| {
        !value.is_empty() && value.len() <= 256 && value.bytes().all(|b| b.is_ascii_graphic())
    };
    (visible(&email) && visible(&token)).then(|| Account {
        host,
        email,
        token: token.into(),
    })
}

/// The host of an https site address; nothing for any other shape, so the
/// token never goes to a plain-text address, a path, or another user's
/// host.
pub(super) fn site_host(url: &str) -> Option<String> {
    let host = url.trim().strip_prefix("https://")?.trim_end_matches('/');
    let valid = host.len() <= 253
        && host.contains('.')
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-']);
    valid.then(|| host.to_ascii_lowercase())
}

/// Lists `source`'s project's open issues as `account`.
pub(crate) fn sync(
    source: &SourceKey,
    account: Option<&Account>,
    cancelled: &impl Fn() -> bool,
) -> super::Result<Listing> {
    let account = account.ok_or(Error::MissingAccount)?;
    if account.host != source.host {
        return Err(Error::BadUrl.into());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(TIMEOUT))
        .max_redirects(0)
        .http_status_as_error(false)
        .build()
        .into();
    let mut fetch = |after: Option<String>| {
        if cancelled() {
            return Err(super::Error::Cancelled);
        }
        Ok(fetch_page(&agent, account, &source.repository, after)?)
    };
    full(source, &mut fetch)
}

/// Reads pages by token until Jira has no more, or [`MAX_OPEN`] issues.
pub(super) fn full(
    source: &SourceKey,
    fetch: &mut impl FnMut(Option<String>) -> super::Result<Page>,
) -> super::Result<Listing> {
    let mut items = Vec::new();
    let mut after = None;
    let mut complete = true;
    loop {
        let page = fetch(after)?;
        items.extend(page.issues.into_iter().map(|issue| issue.into_item(source)));
        match page.next_page_token.filter(|token| !token.is_empty()) {
            Some(token) => after = Some(token),
            None => break,
        }
        if items.len() >= MAX_OPEN {
            complete = false;
            break;
        }
    }
    Ok(Listing { items, complete })
}

fn fetch_page(
    agent: &ureq::Agent,
    account: &Account,
    project: &str,
    after: Option<String>,
) -> Result<Page, Error> {
    let jql = format!("project = \"{project}\" AND statusCategory != Done ORDER BY created DESC");
    let mut request = agent
        .get(format!("https://{}/rest/api/3/search/jql", account.host))
        .header("User-Agent", "Herdr-GPUI")
        .header("Accept", "application/json")
        .header("Authorization", authorization(account)?)
        .query("jql", jql)
        .query("fields", FIELDS)
        .query("maxResults", "100");
    if let Some(token) = after {
        request = request.query("nextPageToken", token);
    }
    let mut reply = request
        .call()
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
    match status {
        401 | 403 => Err(Error::Authentication),
        429 => Err(Error::RateLimit),
        _ => parse(&bytes, status),
    }
}

/// Basic authentication with the account's email and token.
pub(super) fn authorization(account: &Account) -> Result<ureq::http::HeaderValue, Error> {
    let pair = Zeroizing::new(format!(
        "{}:{}",
        account.email,
        account.token.expose_secret()
    ));
    let text = Zeroizing::new(format!("Basic {}", base64(pair.as_bytes())));
    let mut header = ureq::http::HeaderValue::from_str(&text).map_err(|_| Error::Token)?;
    header.set_sensitive(true);
    Ok(header)
}

/// Standard base64 with padding; the one place this module needs it.
pub(super) fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk
            .iter()
            .enumerate()
            .fold(0u32, |n, (at, byte)| n | u32::from(*byte) << (16 - 8 * at));
        for at in 0..4 {
            if at <= chunk.len() {
                out.push(char::from(ALPHABET[(n >> (18 - 6 * at) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The issues page in `bytes`, or why Jira gave none.
pub(super) fn parse(bytes: &[u8], status: u16) -> Result<Page, Error> {
    serde_json::from_slice(bytes).map_err(|error| match status {
        200 => Error::Json(error),
        status => Error::Status(status),
    })
}

#[derive(Deserialize)]
pub(super) struct Page {
    issues: Vec<Issue>,
    #[serde(rename = "nextPageToken")]
    next_page_token: Option<String>,
}

#[derive(Deserialize)]
struct Issue {
    key: String,
    fields: Fields,
}

#[derive(Deserialize)]
struct Fields {
    summary: String,
    description: Option<serde_json::Value>,
    status: Status,
    #[serde(default)]
    labels: Vec<String>,
    creator: Option<Person>,
    priority: Option<Priority>,
    created: Option<String>,
    updated: Option<String>,
    parent: Option<Keyed>,
    #[serde(default)]
    issuelinks: Vec<Link>,
}

#[derive(Deserialize)]
struct Status {
    #[serde(rename = "statusCategory")]
    category: Option<Category>,
}

#[derive(Deserialize)]
struct Category {
    key: String,
}

#[derive(Deserialize)]
struct Person {
    #[serde(rename = "displayName")]
    display_name: String,
}

#[derive(Deserialize)]
struct Priority {
    name: String,
}

#[derive(Deserialize)]
struct Keyed {
    key: String,
}

#[derive(Deserialize)]
struct Link {
    #[serde(rename = "type")]
    kind: LinkType,
    #[serde(rename = "inwardIssue")]
    inward: Option<Keyed>,
}

#[derive(Deserialize)]
struct LinkType {
    name: String,
}

impl Issue {
    fn into_item(self, source: &SourceKey) -> Item {
        let fields = self.fields;
        Item {
            key: ItemKey {
                source: source.clone(),
                native_id: self.key.clone(),
            },
            url: Some(format!("https://{}/browse/{}", source.host, self.key)),
            identifier: self.key,
            title: fields.summary,
            description: fields
                .description
                .map(|value| description(&value))
                .filter(|body| !body.trim().is_empty()),
            // The list reads `open`, `in_progress` and `closed`.
            state: match fields.status.category.as_ref().map(|c| c.key.as_str()) {
                Some("indeterminate") => "in_progress",
                Some("done") => "closed",
                _ => "open",
            }
            .to_owned(),
            author: fields.creator.map(|person| person.display_name),
            labels: fields.labels,
            parent_id: fields.parent.map(|parent| parent.key),
            // On an issue, a link with an inward issue reads "is blocked by".
            blocked_by: fields
                .issuelinks
                .into_iter()
                .filter(|link| link.kind.name.eq_ignore_ascii_case("blocks"))
                .filter_map(|link| link.inward.map(|issue| issue.key))
                .collect(),
            // Jira's Highest is the list's P0.
            priority: fields.priority.and_then(|priority| {
                match priority.name.to_ascii_lowercase().as_str() {
                    "highest" | "blocker" => Some(0),
                    "high" | "critical" | "major" => Some(1),
                    "medium" => Some(2),
                    "low" | "minor" => Some(3),
                    "lowest" | "trivial" => Some(4),
                    _ => None,
                }
            }),
            created_at: fields.created.as_deref().and_then(time),
            updated_at: fields.updated.as_deref().and_then(time),
            pull_request: None,
            activity: None,
        }
    }
}

/// Jira writes `2026-10-01T10:00:00.000+0700`, an offset without a colon.
fn time(text: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S%.3f%z")
        .or_else(|_| DateTime::parse_from_rfc3339(text))
        .ok()
        .map(|at| at.to_utc())
}

/// A description as text: Atlassian Document Format flattened to lines, or
/// a plain string as it is. At most [`MAX_DESCRIPTION`] characters.
fn description(value: &serde_json::Value) -> String {
    let mut text = String::new();
    match value {
        serde_json::Value::String(plain) => text.push_str(plain),
        other => document(other, &mut text),
    }
    text.chars().take(MAX_DESCRIPTION).collect()
}

fn document(node: &serde_json::Value, out: &mut String) {
    if out.len() > MAX_DESCRIPTION * 4 {
        return;
    }
    let kind = node.get("type").and_then(serde_json::Value::as_str);
    match kind {
        Some("text") => {
            if let Some(text) = node.get("text").and_then(serde_json::Value::as_str) {
                out.push_str(text);
            }
            return;
        }
        Some("hardBreak") => {
            out.push('\n');
            return;
        }
        Some("mention" | "emoji" | "inlineCard") => {
            let attrs = node.get("attrs");
            let text = ["text", "shortName", "url"]
                .iter()
                .find_map(|key| attrs?.get(key)?.as_str());
            if let Some(text) = text {
                out.push_str(text);
            }
            return;
        }
        Some("listItem") => out.push_str("- "),
        _ => {}
    }
    for child in node
        .get("content")
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
    {
        document(child, out);
    }
    if matches!(
        kind,
        Some("paragraph" | "heading" | "codeBlock" | "listItem" | "blockquote" | "tableRow")
    ) && !out.ends_with('\n')
    {
        out.push('\n');
    }
}
