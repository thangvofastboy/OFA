//! Bounded, sanitized JSON parsers for a paired peer's HTTP responses.
use super::{
    MAX_CONFIRM, MAX_ITEMS, MAX_LABEL, PeerAgentPane, PeerClaudeCommand, PeerClaudePreview,
    PeerCleanup, PeerCleanupItem, PeerCleanupScan, PeerHealth, PeerOverview, PeerPr, PeerPrCheck,
    PeerTask, PeerTaskLimits, PeerTasksView, PeerUsageRow, sanitize_text,
};
use serde_json::Value;

fn str_field(obj: &Value, key: &str, max: usize) -> String {
    obj.get(key)
        .and_then(Value::as_str)
        .map(|s| sanitize_text(s, max))
        .unwrap_or_default()
}

fn f32_field(obj: &Value, key: &str) -> Option<f32> {
    obj.get(key)
        .and_then(Value::as_f64)
        .filter(|v| v.is_finite())
        .map(|v| v as f32)
}

pub(crate) fn parse_health(value: &Value) -> PeerHealth {
    let memory = value.get("memory");
    let disk = value.get("disk");
    let load = value
        .get("load")
        .and_then(Value::as_array)
        .filter(|arr| arr.len() >= 3)
        .and_then(|arr| {
            let one = arr[0].as_f64().filter(|v| v.is_finite())? as f32;
            let five = arr[1].as_f64().filter(|v| v.is_finite())? as f32;
            let fifteen = arr[2].as_f64().filter(|v| v.is_finite())? as f32;
            Some([one, five, fifteen])
        });
    PeerHealth {
        cores: value
            .get("cores")
            .and_then(Value::as_u64)
            .and_then(|v| u32::try_from(v).ok()),
        cpu: f32_field(value, "cpu"),
        disk_available: disk
            .and_then(|d| d.get("available"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
        disk_percent: disk.and_then(|d| f32_field(d, "percent")),
        disk_total: disk
            .and_then(|d| d.get("total"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
        load,
        memory_percent: memory.and_then(|m| f32_field(m, "percent")),
        memory_total: memory
            .and_then(|m| m.get("total"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
        memory_used: memory
            .and_then(|m| m.get("used"))
            .and_then(Value::as_u64)
            .unwrap_or(0),
        uptime_secs: value.get("uptime").and_then(Value::as_u64),
    }
}

pub(crate) fn parse_overview(value: &Value) -> PeerOverview {
    let mut usage = Vec::new();
    if let Some(providers) = value
        .get("usage")
        .and_then(|u| u.get("providers"))
        .and_then(Value::as_array)
    {
        for row in providers {
            let provider = str_field(row, "name", 64);
            let plan = str_field(row, "plan", 64);
            let windows = row.get("windows").and_then(Value::as_array);
            if let Some(windows) = windows.filter(|w| !w.is_empty()) {
                for window in windows {
                    if usage.len() >= MAX_ITEMS {
                        break;
                    }
                    usage.push(PeerUsageRow {
                        plan: plan.clone(),
                        provider: provider.clone(),
                        used_percent: f32_field(window, "used"),
                        window_title: str_field(window, "title", 64),
                    });
                }
            } else if usage.len() < MAX_ITEMS {
                usage.push(PeerUsageRow {
                    plan,
                    provider,
                    used_percent: None,
                    window_title: String::new(),
                });
            }
            if usage.len() >= MAX_ITEMS {
                break;
            }
        }
    } else if let Some(rows) = value.get("usage").and_then(Value::as_array) {
        for row in rows.iter().take(MAX_ITEMS) {
            usage.push(PeerUsageRow {
                plan: str_field(row, "plan", 64),
                provider: str_field(row, "provider", 64),
                used_percent: f32_field(row, "used_percent"),
                window_title: str_field(row, "window_title", 64),
            });
        }
    }
    PeerOverview {
        device: str_field(value, "device", MAX_LABEL),
        login_waiting: value.get("login").and_then(Value::as_str) == Some("waiting"),
        phone_cleanup: str_field(value, "phone_cleanup", 64),
        usage,
    }
}

pub(crate) fn parse_pr(value: &Value) -> Option<PeerPr> {
    let top_allow_merge = value
        .get("allow_merge")
        .and_then(Value::as_bool)
        .unwrap_or(false);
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
    let merge_methods = parse_string_list(pr, "merge_methods", 8, 32);
    let merge_block = pr
        .get("merge_block")
        .and_then(Value::as_str)
        .map(|s| sanitize_text(s, MAX_LABEL))
        .filter(|s| !s.is_empty());
    let allow_merge = pr
        .get("allow_merge")
        .and_then(Value::as_bool)
        .unwrap_or(top_allow_merge);
    Some(PeerPr {
        allow_merge,
        base: str_field(pr, "base", 128),
        checks,
        head: str_field(pr, "head", 128),
        head_oid: str_field(pr, "head_oid", 64),
        merge_block,
        merge_methods,
        mergeable: pr
            .get("mergeable")
            .and_then(Value::as_bool)
            .unwrap_or(false),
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
    // The computer sends its internally tagged state, `{"state": "scanning", ...}`.
    let Some(map) = value.as_object() else {
        return String::new();
    };
    if let Some(phase) = map.get("state").and_then(Value::as_str) {
        return sanitize_text(phase, 64);
    }
    if let Some(key) = map.keys().next() {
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
    let total_bytes = items
        .iter()
        .fold(0u64, |acc, item| acc.saturating_add(item.bytes));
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
