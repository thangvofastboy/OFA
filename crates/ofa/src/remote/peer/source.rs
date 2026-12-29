//! Typed, bounded, cancellable fetches and confirmed write actions against a
//! paired peer's JSON routes. Every call goes through [`Client::send`], which
//! proves the pinned Ed25519 key before sending a token or secret. All text
//! from the peer is untrusted data: control characters are replaced and lists
//! and strings are bounded. Never call these on the UI thread.
mod parse;

pub(crate) use parse::*;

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

fn valid_hex_oid(oid: &str) -> bool {
    matches!(oid.len(), 40 | 64) && oid.bytes().all(|b| b.is_ascii_hexdigit())
}

fn check_cancelled(cancelled: &AtomicBool) -> Result<()> {
    if cancelled.load(Ordering::Acquire) {
        return Err(Error::Cancelled);
    }
    Ok(())
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PeerHealth {
    pub(crate) cores: Option<u32>,
    pub(crate) cpu: Option<f32>,
    pub(crate) disk_available: u64,
    pub(crate) disk_percent: Option<f32>,
    pub(crate) disk_total: u64,
    pub(crate) load: Option<[f32; 3]>,
    pub(crate) memory_percent: Option<f32>,
    pub(crate) memory_total: u64,
    pub(crate) memory_used: u64,
    pub(crate) uptime_secs: Option<u64>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PeerUsageRow {
    pub(crate) plan: String,
    pub(crate) provider: String,
    pub(crate) used_percent: Option<f32>,
    pub(crate) window_title: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PeerOverview {
    pub(crate) device: String,
    pub(crate) login_waiting: bool,
    pub(crate) phone_cleanup: String,
    pub(crate) usage: Vec<PeerUsageRow>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerPrCheck {
    pub(crate) name: String,
    pub(crate) outcome: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PeerPr {
    pub(crate) allow_merge: bool,
    pub(crate) base: String,
    pub(crate) checks: Vec<PeerPrCheck>,
    pub(crate) head: String,
    pub(crate) head_oid: String,
    pub(crate) merge_block: Option<String>,
    pub(crate) merge_methods: Vec<String>,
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

pub(crate) fn fetch_health(
    client: &Client,
    token: &Token,
    cancelled: &AtomicBool,
) -> Result<PeerHealth> {
    check_cancelled(cancelled)?;
    let value = client.send(
        "/api/health",
        None,
        Credential::Token {
            token,
            secret: None,
        },
    )?;
    Ok(parse_health(&value))
}

pub(crate) fn fetch_overview(
    client: &Client,
    token: &Token,
    cancelled: &AtomicBool,
) -> Result<PeerOverview> {
    check_cancelled(cancelled)?;
    let value = client.send(
        "/api/overview",
        None,
        Credential::Token {
            token,
            secret: None,
        },
    )?;
    Ok(parse_overview(&value))
}

pub(crate) fn fetch_pr(
    client: &Client,
    token: &Token,
    cancelled: &AtomicBool,
) -> Result<Option<PeerPr>> {
    check_cancelled(cancelled)?;
    let value = client.send(
        "/api/pr",
        None,
        Credential::Token {
            token,
            secret: None,
        },
    )?;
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
    let value = client.send(
        "/api/agents",
        None,
        Credential::Token {
            token,
            secret: None,
        },
    )?;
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
        TaskAction::Limits { id, limits, was } => {
            (*id, "limits", json!({ "was": was, "limits": limits }))
        }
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

pub(crate) fn cleanup_open(
    client: &Client,
    token: &Token,
    cancelled: &AtomicBool,
) -> Result<Value> {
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

/// Parameters for previewing a Claude command on a paired peer.
pub(crate) struct ClaudePreviewRequest<'a> {
    pub(crate) id: &'a str,
    pub(crate) slots: &'a [String],
    pub(crate) pane_id: &'a str,
    pub(crate) host_id: Option<&'a str>,
}

pub(crate) fn claude_command_preview(
    client: &Client,
    token: &Token,
    secret: &Secret,
    req: ClaudePreviewRequest<'_>,
    cancelled: &AtomicBool,
) -> Result<PeerClaudePreview> {
    let ClaudePreviewRequest {
        id,
        slots,
        pane_id,
        host_id,
    } = req;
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
    head_oid: &str,
    method: &str,
    cancelled: &AtomicBool,
) -> Result<Value> {
    check_cancelled(cancelled)?;
    if !valid_hex_oid(head_oid) || !matches!(method, "merge" | "squash" | "rebase") {
        return Err(Error::Refused { status: 400 });
    }
    client.send(
        "/api/pr/merge",
        Some(json!({ "head": head_oid, "method": method })),
        Credential::Token {
            token,
            secret: None,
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
