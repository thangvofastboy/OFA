//! Typed, bounded, cancellable fetches and confirmed write actions against a
//! paired peer's JSON routes. Every call goes through [`Client::send`], which
//! proves the pinned Ed25519 key before sending a token or secret. All text
//! from the peer is untrusted data: control characters are replaced and lists
//! and strings are bounded. Never call these on the UI thread.
use super::{
    Error, Result,
    link::{self, Client, Credential},
    secret::Secret,
    store::{Peer, Token},
};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};

/// Maximum characters kept for a display label or summary from a peer.
pub(crate) const MAX_LABEL: usize = 256;
/// Maximum characters kept for a confirmation prompt naming a peer action.
pub(crate) const MAX_CONFIRM: usize = 512;
/// Maximum rows parsed from any peer list response.
pub(crate) const MAX_ITEMS: usize = 200;

/// Strips control characters and caps length for safe display as data.
pub(crate) fn sanitize_text(raw: &str, max_chars: usize) -> String {
    raw.chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(max_chars)
        .collect()
}

/// Formats bounded, printable confirmation text naming the peer host and
/// the exact action to be confirmed on the controlling PC.
pub(crate) fn format_confirm(host: &str, action: &str) -> String {
    let host = sanitize_text(host.trim(), 80);
    let action = sanitize_text(action.trim(), MAX_CONFIRM);
    let text = format!("{host}: {action}");
    sanitize_text(&text, MAX_CONFIRM)
}

/// Ensures an ID placed in a URL path segment cannot traverse or inject query
/// parameters.
fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && !id.contains("..")
}

fn check_cancelled(cancelled: &AtomicBool) -> Result<()> {
    if cancelled.load(Ordering::Acquire) {
        return Err(Error::Cancelled);
    }
    Ok(())
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerHealth {
    pub(crate) host: String,
    pub(crate) login_waiting: bool,
    pub(crate) ok: bool,
    pub(crate) version: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PeerUsageRow {
    pub(crate) plan: String,
    pub(crate) provider: String,
    pub(crate) used_percent: Option<f32>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PeerOverview {
    pub(crate) company: String,
    pub(crate) host: String,
    pub(crate) login_waiting: bool,
    pub(crate) usage: Vec<PeerUsageRow>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerPrCheck {
    pub(crate) name: String,
    pub(crate) outcome: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerPr {
    pub(crate) base: String,
    pub(crate) checks: Vec<PeerPrCheck>,
    pub(crate) head: String,
    pub(crate) mergeable: bool,
    pub(crate) number: u64,
    pub(crate) state: String,
    pub(crate) title: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerTask {
    pub(crate) depth: u32,
    pub(crate) goal: String,
    pub(crate) id: String,
    pub(crate) profile: String,
    pub(crate) role: String,
    pub(crate) state: String,
    pub(crate) waiting_approval: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerCleanupItem {
    pub(crate) bytes: u64,
    pub(crate) group: String,
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) safe: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerCleanup {
    pub(crate) items: Vec<PeerCleanupItem>,
    pub(crate) scan_id: String,
    pub(crate) state: String,
    pub(crate) total_bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerClaudeCommand {
    pub(crate) destructive: bool,
    pub(crate) group: String,
    pub(crate) id: String,
    pub(crate) label: String,
    pub(crate) preview: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TaskAction {
    Approve {
        id: String,
    },
    Cancel {
        id: String,
    },
    Limits {
        id: String,
        max_running: u32,
        max_total: u32,
    },
    Profile {
        id: String,
        profile: String,
    },
    Retry {
        id: String,
    },
}

fn str_field(obj: &Value, key: &str, max: usize) -> String {
    obj.get(key)
        .and_then(Value::as_str)
        .map(|s| sanitize_text(s, max))
        .unwrap_or_default()
}

pub(crate) fn parse_health(value: &Value) -> PeerHealth {
    PeerHealth {
        host: str_field(value, "host", MAX_LABEL),
        login_waiting: value.get("login").and_then(Value::as_str) == Some("waiting"),
        ok: value.get("ok").and_then(Value::as_bool).unwrap_or(false),
        version: str_field(value, "version", 64),
    }
}

pub(crate) fn parse_overview(value: &Value) -> PeerOverview {
    let usage = value
        .get("usage")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .take(MAX_ITEMS)
                .map(|row| PeerUsageRow {
                    plan: str_field(row, "plan", 64),
                    provider: str_field(row, "provider", 64),
                    used_percent: row
                        .get("used_percent")
                        .and_then(Value::as_f64)
                        .filter(|v| v.is_finite())
                        .map(|v| v as f32),
                })
                .collect()
        })
        .unwrap_or_default();
    PeerOverview {
        company: str_field(value, "company", MAX_LABEL),
        host: str_field(value, "host", MAX_LABEL),
        login_waiting: value.get("login").and_then(Value::as_str) == Some("waiting"),
        usage,
    }
}

pub(crate) fn parse_pr(value: &Value) -> Option<PeerPr> {
    let pr = value.get("pr").filter(|v| v.is_object()).unwrap_or(value);
    let number = pr.get("number").and_then(Value::as_u64)?;
    let checks = pr
        .get("checks")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .take(MAX_ITEMS)
                .map(|row| PeerPrCheck {
                    name: str_field(row, "name", MAX_LABEL),
                    outcome: str_field(row, "outcome", 64),
                })
                .collect()
        })
        .unwrap_or_default();
    Some(PeerPr {
        base: str_field(pr, "base", 128),
        checks,
        head: str_field(pr, "head", 128),
        mergeable: pr.get("mergeable").and_then(Value::as_bool).unwrap_or(false),
        number,
        state: str_field(pr, "state", 64),
        title: str_field(pr, "title", MAX_LABEL),
    })
}

pub(crate) fn parse_tasks(value: &Value) -> Vec<PeerTask> {
    let rows = value
        .get("tasks")
        .and_then(Value::as_array)
        .or_else(|| value.as_array());
    rows.map(|items| {
        items
            .iter()
            .take(MAX_ITEMS)
            .filter_map(|row| {
                let id = str_field(row, "id", 128);
                if id.is_empty() {
                    return None;
                }
                Some(PeerTask {
                    depth: row.get("depth").and_then(Value::as_u64).unwrap_or(0) as u32,
                    goal: str_field(row, "goal", MAX_LABEL),
                    id,
                    profile: str_field(row, "profile", 64),
                    role: str_field(row, "role", 64),
                    state: str_field(row, "state", 64),
                    waiting_approval: row
                        .get("waiting_approval")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                })
            })
            .collect()
    })
    .unwrap_or_default()
}

pub(crate) fn parse_cleanup(value: &Value) -> PeerCleanup {
    let items = value
        .get("items")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .take(MAX_ITEMS)
                .filter_map(|row| {
                    let id = str_field(row, "id", 128);
                    if id.is_empty() {
                        return None;
                    }
                    Some(PeerCleanupItem {
                        bytes: row.get("bytes").and_then(Value::as_u64).unwrap_or(0),
                        group: str_field(row, "group", 64),
                        id,
                        label: str_field(row, "label", MAX_LABEL),
                        safe: row.get("safe").and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    PeerCleanup {
        items,
        scan_id: str_field(value, "scan_id", 128),
        state: str_field(value, "state", 64),
        total_bytes: value
            .get("total_bytes")
            .and_then(Value::as_u64)
            .unwrap_or(0),
    }
}

pub(crate) fn parse_claude_commands(value: &Value) -> Vec<PeerClaudeCommand> {
    let rows = value
        .get("commands")
        .and_then(Value::as_array)
        .or_else(|| value.as_array());
    rows.map(|items| {
        items
            .iter()
            .take(MAX_ITEMS)
            .filter_map(|row| {
                let id = str_field(row, "id", 128);
                if id.is_empty() {
                    return None;
                }
                Some(PeerClaudeCommand {
                    destructive: row
                        .get("destructive")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    group: str_field(row, "group", 64),
                    id,
                    label: str_field(row, "label", MAX_LABEL),
                    preview: str_field(row, "preview", MAX_CONFIRM),
                })
            })
            .collect()
    })
    .unwrap_or_default()
}

pub(crate) fn fetch_health(client: &Client, token: &Token, cancelled: &AtomicBool) -> Result<PeerHealth> {
    check_cancelled(cancelled)?;
    let value = client.send("/api/health", None, Credential::Token { token, secret: None })?;
    Ok(parse_health(&value))
}

pub(crate) fn fetch_overview(client: &Client, token: &Token, cancelled: &AtomicBool) -> Result<PeerOverview> {
    check_cancelled(cancelled)?;
    let value = client.send("/api/overview", None, Credential::Token { token, secret: None })?;
    Ok(parse_overview(&value))
}

pub(crate) fn fetch_pr(client: &Client, token: &Token, cancelled: &AtomicBool) -> Result<Option<PeerPr>> {
    check_cancelled(cancelled)?;
    let value = client.send("/api/pr", None, Credential::Token { token, secret: None })?;
    Ok(parse_pr(&value))
}

pub(crate) fn fetch_tasks(client: &Client, token: &Token, cancelled: &AtomicBool) -> Result<Vec<PeerTask>> {
    check_cancelled(cancelled)?;
    let value = client.send("/api/tasks", None, Credential::Token { token, secret: None })?;
    Ok(parse_tasks(&value))
}

pub(crate) fn fetch_cleanup(client: &Client, token: &Token, cancelled: &AtomicBool) -> Result<PeerCleanup> {
    check_cancelled(cancelled)?;
    let value = client.send("/api/cleanup", None, Credential::Token { token, secret: None })?;
    Ok(parse_cleanup(&value))
}

pub(crate) fn fetch_claude_commands(
    client: &Client,
    token: &Token,
    cancelled: &AtomicBool,
) -> Result<Vec<PeerClaudeCommand>> {
    check_cancelled(cancelled)?;
    let value = client.send(
        "/api/claude/commands",
        None,
        Credential::Token { token, secret: None },
    )?;
    Ok(parse_claude_commands(&value))
}

/// Sends a confirmed task action using the peer's exact `/api/tasks/{id}/...`
/// route and session terminal secret.
pub(crate) fn send_task_action(
    client: &Client,
    token: &Token,
    secret: &Secret,
    action: &TaskAction,
    cancelled: &AtomicBool,
) -> Result<Value> {
    check_cancelled(cancelled)?;
    let (id, suffix, body) = match action {
        TaskAction::Approve { id } => (id.as_str(), "approve", json!({})),
        TaskAction::Cancel { id } => (id.as_str(), "cancel", json!({})),
        TaskAction::Retry { id } => (id.as_str(), "retry", json!({})),
        TaskAction::Limits {
            id,
            max_running,
            max_total,
        } => (
            id.as_str(),
            "limits",
            json!({ "max_running": max_running, "max_total": max_total }),
        ),
        TaskAction::Profile { id, profile } => (
            id.as_str(),
            "profile",
            json!({ "profile": sanitize_text(profile, 64) }),
        ),
    };
    if !valid_id(id) {
        return Err(Error::Refused { status: 400 });
    }
    let path = format!("/api/tasks/{id}/{suffix}");
    client.send(
        &path,
        Some(body),
        Credential::Token {
            token,
            secret: Some(secret),
        },
    )
}

pub(crate) fn cleanup_open(
    client: &Client,
    token: &Token,
    secret: &Secret,
    cancelled: &AtomicBool,
) -> Result<Value> {
    check_cancelled(cancelled)?;
    client.send(
        "/api/cleanup/open",
        Some(json!({})),
        Credential::Token {
            token,
            secret: Some(secret),
        },
    )
}

pub(crate) fn cleanup_remove(
    client: &Client,
    token: &Token,
    secret: &Secret,
    scan_id: &str,
    ids: &[String],
    cancelled: &AtomicBool,
) -> Result<Value> {
    check_cancelled(cancelled)?;
    if !valid_id(scan_id) || ids.is_empty() || ids.len() > MAX_ITEMS {
        return Err(Error::Refused { status: 400 });
    }
    let ids: Vec<String> = ids.iter().map(|id| sanitize_text(id, 128)).collect();
    client.send(
        "/api/cleanup/remove",
        Some(json!({ "scan_id": scan_id, "ids": ids })),
        Credential::Token {
            token,
            secret: Some(secret),
        },
    )
}

pub(crate) fn claude_command_send(
    client: &Client,
    token: &Token,
    secret: &Secret,
    group: &str,
    id: &str,
    custom: Option<&str>,
    cancelled: &AtomicBool,
) -> Result<Value> {
    check_cancelled(cancelled)?;
    let mut body = json!({
        "group": sanitize_text(group, 64),
        "id": sanitize_text(id, 128),
    });
    if let Some(custom) = custom {
        body["custom"] = json!(sanitize_text(custom, MAX_CONFIRM));
    }
    client.send(
        "/api/claude/commands/send",
        Some(body),
        Credential::Token {
            token,
            secret: Some(secret),
        },
    )
}

pub(crate) fn pr_merge(
    client: &Client,
    token: &Token,
    secret: &Secret,
    method: &str,
    cancelled: &AtomicBool,
) -> Result<Value> {
    check_cancelled(cancelled)?;
    if !matches!(method, "merge" | "squash" | "rebase") {
        return Err(Error::Refused { status: 400 });
    }
    client.send(
        "/api/pr/merge",
        Some(json!({ "method": method })),
        Credential::Token {
            token,
            secret: Some(secret),
        },
    )
}

/// Connects to `peer` over SSH (checking cancellation before connecting) and
/// runs `op` with the proven [`Client`].
pub(crate) fn with_peer<T>(
    peer: &Peer,
    cancelled: &AtomicBool,
    op: impl FnOnce(&Client, &Token) -> Result<T>,
) -> Result<T> {
    check_cancelled(cancelled)?;
    let session = link::connect(peer, cancelled)?;
    op(&session.client, &peer.token)
}
