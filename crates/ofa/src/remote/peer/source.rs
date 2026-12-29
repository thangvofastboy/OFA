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
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    collections::BTreeMap,
    sync::atomic::{AtomicBool, Ordering},
};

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

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub(crate) struct PeerTaskLimits {
    pub(crate) allowed_kinds: Vec<String>,
    pub(crate) allowed_profiles: Vec<String>,
    pub(crate) budget_micro_usd: Option<i64>,
    pub(crate) max_depth: u32,
    pub(crate) max_running: u32,
    pub(crate) max_total: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerTask {
    pub(crate) depth: u32,
    pub(crate) id: i64,
    pub(crate) kind: String,
    pub(crate) parent_id: Option<i64>,
    pub(crate) paused: bool,
    pub(crate) profile: String,
    pub(crate) retried: bool,
    pub(crate) role: String,
    pub(crate) root_id: i64,
    pub(crate) state: String,
    pub(crate) title: String,
}

impl PeerTask {
    pub(crate) fn waiting_approval(&self) -> bool {
        self.state == "awaiting_approval"
    }

    pub(crate) fn is_terminal(&self) -> bool {
        matches!(
            self.state.as_str(),
            "done" | "failed" | "cancelled" | "denied"
        )
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerTasksView {
    pub(crate) limits_by_root: BTreeMap<i64, PeerTaskLimits>,
    pub(crate) profiles: Vec<String>,
    pub(crate) tasks: Vec<PeerTask>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerCleanupScan {
    pub(crate) id: u64,
    pub(crate) window: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerCleanupItem {
    pub(crate) bytes: u64,
    pub(crate) group: String,
    pub(crate) id: usize,
    pub(crate) name: String,
    pub(crate) phone: bool,
    pub(crate) ticked: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerCleanup {
    pub(crate) host: Option<String>,
    pub(crate) items: Vec<PeerCleanupItem>,
    pub(crate) scan: Option<PeerCleanupScan>,
    pub(crate) setting: String,
    pub(crate) state: String,
    pub(crate) total_bytes: u64,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerAgentPane {
    pub(crate) host_id: Option<String>,
    pub(crate) label: String,
    pub(crate) pane_id: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerClaudeCommand {
    pub(crate) danger: String,
    pub(crate) group_id: String,
    pub(crate) group_label: String,
    pub(crate) has_slots: bool,
    pub(crate) id: String,
    pub(crate) idle_only: bool,
    pub(crate) label: String,
    pub(crate) section: String,
    pub(crate) template: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerClaudePreview {
    pub(crate) danger: String,
    pub(crate) host: String,
    pub(crate) host_id: String,
    pub(crate) idle_only: bool,
    pub(crate) tab: String,
    pub(crate) text: String,
    pub(crate) token: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum TaskAction {
    Approve {
        id: i64,
    },
    Cancel {
        id: i64,
    },
    Limits {
        id: i64,
        limits: PeerTaskLimits,
        was: PeerTaskLimits,
    },
    Profile {
        id: i64,
        profile: String,
    },
    Retry {
        id: i64,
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

fn parse_string_list(obj: &Value, key: &str, max_items: usize, max_chars: usize) -> Vec<String> {
    obj.get(key)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .take(max_items)
                .filter_map(Value::as_str)
                .map(|s| sanitize_text(s, max_chars))
                .collect()
        })
        .unwrap_or_default()
}

fn parse_limits(value: &Value) -> Option<PeerTaskLimits> {
    let obj = value.as_object()?;
    let count = |key: &str| obj.get(key).and_then(Value::as_u64).map(|v| v as u32);
    Some(PeerTaskLimits {
        allowed_kinds: parse_string_list(value, "allowed_kinds", 32, 32),
        allowed_profiles: parse_string_list(value, "allowed_profiles", 64, 64),
        budget_micro_usd: obj.get("budget_micro_usd").and_then(Value::as_i64),
        max_depth: count("max_depth")?,
        max_running: count("max_running")?,
        max_total: count("max_total")?,
    })
}

pub(crate) fn parse_tasks(value: &Value) -> PeerTasksView {
    let rows = value
        .get("tasks")
        .and_then(Value::as_array)
        .or_else(|| value.as_array());
    let tasks = rows
        .map(|items| {
            items
                .iter()
                .take(MAX_ITEMS)
                .filter_map(|row| {
                    let id = row.get("id").and_then(Value::as_i64).filter(|id| *id > 0)?;
                    let title = {
                        let t = str_field(row, "title", MAX_LABEL);
                        if t.is_empty() {
                            str_field(row, "goal", MAX_LABEL)
                        } else {
                            t
                        }
                    };
                    Some(PeerTask {
                        depth: row.get("depth").and_then(Value::as_u64).unwrap_or(0) as u32,
                        id,
                        kind: str_field(row, "kind", 32),
                        parent_id: row
                            .get("parent_id")
                            .and_then(Value::as_i64)
                            .filter(|id| *id > 0),
                        paused: row.get("paused").and_then(Value::as_bool).unwrap_or(false),
                        profile: str_field(row, "profile", 64),
                        retried: row.get("retried").and_then(Value::as_bool).unwrap_or(false),
                        role: str_field(row, "role", 64),
                        root_id: row
                            .get("root_id")
                            .and_then(Value::as_i64)
                            .filter(|id| *id > 0)
                            .unwrap_or(id),
                        state: str_field(row, "state", 64),
                        title,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let limits_by_root = value
        .get("trees")
        .and_then(Value::as_object)
        .map(|trees| {
            trees
                .iter()
                .take(MAX_ITEMS)
                .filter_map(|(key, tree)| {
                    let root_id = key.parse::<i64>().ok().filter(|id| *id > 0)?;
                    let limits = parse_limits(tree.get("limits")?)?;
                    Some((root_id, limits))
                })
                .collect()
        })
        .unwrap_or_default();
    let profiles = value
        .get("defaults")
        .and_then(|defaults| defaults.get("profiles"))
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .take(64)
                .filter(|row| row.get("disabled").and_then(Value::as_bool) != Some(true))
                .filter_map(|row| row.get("name").and_then(Value::as_str))
                .map(|name| sanitize_text(name, 64))
                .filter(|name| !name.is_empty())
                .collect()
        })
        .unwrap_or_default();
    PeerTasksView {
        limits_by_root,
        profiles,
        tasks,
    }
}

fn parse_size_bytes(value: Option<&Value>) -> u64 {
    let Some(value) = value else { return 0 };
    if let Some(n) = value.as_u64() {
        return n;
    }
    if let Some(obj) = value.as_object() {
        for key in ["bytes", "Exact", "AtLeast", "Bytes"] {
            if let Some(n) = obj.get(key).and_then(Value::as_u64) {
                return n;
            }
        }
    }
    0
}

fn parse_cleanup_state(value: Option<&Value>) -> String {
    let Some(value) = value else {
        return String::new();
    };
    if let Some(s) = value.as_str() {
        return sanitize_text(s, 64);
    }
    if let Some(key) = value.as_object().and_then(|map| map.keys().next()) {
        return sanitize_text(key, 64);
    }
    String::new()
}

pub(crate) fn parse_cleanup(value: &Value) -> PeerCleanup {
    let scan = value.get("scan").and_then(|scan| {
        let id = scan.get("id").and_then(Value::as_u64)?;
        let window = match scan.get("window")? {
            Value::String(s) => sanitize_text(s, 64),
            Value::Number(n) => n.to_string(),
            _ => return None,
        };
        if window.is_empty() {
            return None;
        }
        Some(PeerCleanupScan { id, window })
    });
    let items: Vec<PeerCleanupItem> = value
        .get("lines")
        .or_else(|| value.get("items"))
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .take(crate::cleanup::MAX_PHONE_IDS)
                .filter_map(|row| {
                    let id = usize::try_from(row.get("id").and_then(Value::as_u64)?).ok()?;
                    let name = {
                        let n = str_field(row, "name", MAX_LABEL);
                        if n.is_empty() {
                            str_field(row, "label", MAX_LABEL)
                        } else {
                            n
                        }
                    };
                    let bytes = row
                        .get("bytes")
                        .and_then(Value::as_u64)
                        .unwrap_or_else(|| parse_size_bytes(row.get("size")));
                    let phone = row
                        .get("phone")
                        .or_else(|| row.get("safe"))
                        .and_then(Value::as_bool)
                        .unwrap_or(false);
                    Some(PeerCleanupItem {
                        bytes,
                        group: str_field(row, "group", 64),
                        id,
                        name,
                        phone,
                        ticked: row.get("ticked").and_then(Value::as_bool).unwrap_or(false),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let total_bytes = items.iter().fold(0u64, |acc, item| acc.saturating_add(item.bytes));
    let host = value
        .get("host")
        .and_then(Value::as_str)
        .map(|h| sanitize_text(h, 80))
        .filter(|h| !h.is_empty());
    PeerCleanup {
        host,
        items,
        scan,
        setting: str_field(value, "setting", 64),
        state: parse_cleanup_state(value.get("state")),
        total_bytes,
    }
}

pub(crate) fn parse_agents(value: &Value) -> Vec<PeerAgentPane> {
    value
        .get("agents")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .take(MAX_ITEMS)
                .filter_map(|row| {
                    let pane_id = str_field(row, "pane_id", 128);
                    if pane_id.is_empty() {
                        return None;
                    }
                    let label = {
                        let l = str_field(row, "label", MAX_LABEL);
                        if l.is_empty() {
                            str_field(row, "title", MAX_LABEL)
                        } else {
                            l
                        }
                    };
                    let host_id = row
                        .get("host_id")
                        .and_then(Value::as_str)
                        .map(|h| sanitize_text(h, 128))
                        .filter(|h| !h.is_empty());
                    Some(PeerAgentPane {
                        host_id,
                        label,
                        pane_id,
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn parse_claude_commands(value: &Value) -> Vec<PeerClaudeCommand> {
    let mut out = Vec::new();
    if let Some(groups) = value.get("groups").and_then(Value::as_array) {
        for group in groups {
            let group_id = str_field(group, "id", 64);
            let group_label = str_field(group, "label", 64);
            if let Some(rows) = group.get("rows").and_then(Value::as_array) {
                for row in rows {
                    if out.len() >= MAX_ITEMS {
                        return out;
                    }
                    let id = str_field(row, "id", 64);
                    if id.is_empty() {
                        continue;
                    }
                    let has_slots = row
                        .get("slots")
                        .and_then(Value::as_array)
                        .is_some_and(|slots| !slots.is_empty());
                    out.push(PeerClaudeCommand {
                        danger: str_field(row, "danger", 32),
                        group_id: group_id.clone(),
                        group_label: group_label.clone(),
                        has_slots,
                        id,
                        idle_only: row
                            .get("idle_only")
                            .and_then(Value::as_bool)
                            .unwrap_or(false),
                        label: str_field(row, "label", MAX_LABEL),
                        section: str_field(row, "section", 64),
                        template: str_field(row, "template", MAX_CONFIRM),
                    });
                }
            }
        }
        return out;
    }
    out
}

pub(crate) fn parse_claude_preview(value: &Value) -> Option<PeerClaudePreview> {
    let token = value.get("token").and_then(Value::as_str)?;
    if token.len() != 32 || !token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    Some(PeerClaudePreview {
        danger: str_field(value, "danger", 32),
        host: str_field(value, "host", 80),
        host_id: str_field(value, "host_id", 128),
        idle_only: value
            .get("idle_only")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        tab: str_field(value, "tab", MAX_LABEL),
        text: str_field(value, "text", MAX_CONFIRM),
        token: token.to_owned(),
    })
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

pub(crate) fn fetch_tasks(
    client: &Client,
    token: &Token,
    secret: Option<&Secret>,
    cancelled: &AtomicBool,
) -> Result<PeerTasksView> {
    check_cancelled(cancelled)?;
    let value = client.send("/api/tasks", None, Credential::Token { token, secret })?;
    Ok(parse_tasks(&value))
}

pub(crate) fn fetch_cleanup(
    client: &Client,
    token: &Token,
    secret: Option<&Secret>,
    cancelled: &AtomicBool,
) -> Result<PeerCleanup> {
    check_cancelled(cancelled)?;
    let value = client.send("/api/cleanup", None, Credential::Token { token, secret })?;
    Ok(parse_cleanup(&value))
}

pub(crate) fn fetch_agents(
    client: &Client,
    token: &Token,
    cancelled: &AtomicBool,
) -> Result<Vec<PeerAgentPane>> {
    check_cancelled(cancelled)?;
    let value = client.send("/api/agents", None, Credential::Token { token, secret: None })?;
    Ok(parse_agents(&value))
}

pub(crate) fn fetch_claude_commands(
    client: &Client,
    token: &Token,
    secret: Option<&Secret>,
    cancelled: &AtomicBool,
) -> Result<Vec<PeerClaudeCommand>> {
    check_cancelled(cancelled)?;
    let value = client.send(
        "/api/claude/commands",
        None,
        Credential::Token { token, secret },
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
        TaskAction::Approve { id } => (*id, "approve", json!({})),
        TaskAction::Cancel { id } => (*id, "cancel", json!({})),
        TaskAction::Retry { id } => (*id, "retry", json!({})),
        TaskAction::Limits { id, limits, was } => (
            *id,
            "limits",
            json!({ "was": was, "limits": limits }),
        ),
        TaskAction::Profile { id, profile } => {
            if profile != "auto" && !crate::company::valid_name(profile) {
                return Err(Error::Refused { status: 400 });
            }
            (*id, "profile", json!({ "profile": profile }))
        }
    };
    if id <= 0 {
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

pub(crate) fn cleanup_open(client: &Client, token: &Token, cancelled: &AtomicBool) -> Result<Value> {
    check_cancelled(cancelled)?;
    client.send(
        "/api/cleanup/open",
        Some(json!({})),
        Credential::Token {
            token,
            secret: None,
        },
    )
}

pub(crate) fn cleanup_remove(
    client: &Client,
    token: &Token,
    secret: &Secret,
    scan: &PeerCleanupScan,
    ids: &[usize],
    cancelled: &AtomicBool,
) -> Result<Value> {
    check_cancelled(cancelled)?;
    if scan.window.is_empty() || ids.is_empty() || ids.len() > crate::cleanup::MAX_PHONE_IDS {
        return Err(Error::Refused { status: 400 });
    }
    client.send(
        "/api/cleanup/remove",
        Some(json!({ "scan": scan.id, "window": scan.window, "ids": ids })),
        Credential::Token {
            token,
            secret: Some(secret),
        },
    )
}

pub(crate) fn claude_command_preview(
    client: &Client,
    token: &Token,
    secret: &Secret,
    id: &str,
    slots: &[String],
    pane_id: &str,
    host_id: Option<&str>,
    cancelled: &AtomicBool,
) -> Result<PeerClaudePreview> {
    check_cancelled(cancelled)?;
    if !valid_id(id) || !valid_id(pane_id) || slots.len() > 8 {
        return Err(Error::Refused { status: 400 });
    }
    let slots: Vec<String> = slots.iter().map(|s| sanitize_text(s, 256)).collect();
    let mut body = json!({
        "id": id,
        "slots": slots,
        "pane_id": pane_id,
    });
    if let Some(host_id) = host_id.filter(|h| !h.is_empty()) {
        body["host_id"] = json!(sanitize_text(host_id, 128));
    }
    let value = client.send(
        "/api/claude/commands/preview",
        Some(body),
        Credential::Token {
            token,
            secret: Some(secret),
        },
    )?;
    parse_claude_preview(&value).ok_or(Error::Refused { status: 502 })
}

pub(crate) fn claude_command_send(
    client: &Client,
    token: &Token,
    secret: &Secret,
    preview_token: &str,
    confirmed: bool,
    cancelled: &AtomicBool,
) -> Result<Value> {
    check_cancelled(cancelled)?;
    if preview_token.len() != 32 || !preview_token.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(Error::Refused { status: 400 });
    }
    client.send(
        "/api/claude/commands/send",
        Some(json!({ "token": preview_token, "confirmed": confirmed })),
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
