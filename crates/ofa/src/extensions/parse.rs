//! Reads what the tools print. Each parser takes the text of one command and
//! ignores what it does not know, so a newer tool with extra fields still
//! shows. Counts are bounded: a long list is cut, not read whole.

use super::{Entry, Plugin, Server, ServerStatus};
use serde_json::Value;

const MAX_ROWS: usize = 500;
/// Characters of a description kept.
const DESCRIPTION_LIMIT: usize = 300;

/// `herdr plugin list --json`: `{"result": {"plugins": [...]}}`.
pub(crate) fn parse_herdr_plugins(text: &str) -> Vec<Plugin> {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    let plugins = value
        .pointer("/result/plugins")
        .and_then(Value::as_array)
        .into_iter()
        .flatten();
    plugins
        .take(MAX_ROWS)
        .filter_map(|plugin| {
            let id = string(plugin, "plugin_id")?;
            Some(Plugin {
                name: string(plugin, "name").unwrap_or_else(|| id.clone()),
                version: string(plugin, "version").unwrap_or_default(),
                description: clip(&string(plugin, "description").unwrap_or_default()),
                enabled: plugin
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                id,
            })
        })
        .collect()
}

/// `claude plugin list --json`: an array of `{"id": "name@marketplace", ...}`.
pub(crate) fn parse_claude_plugins(text: &str) -> Vec<Plugin> {
    let Ok(Value::Array(plugins)) = serde_json::from_str::<Value>(text) else {
        return Vec::new();
    };
    plugins
        .iter()
        .take(MAX_ROWS)
        .filter_map(|plugin| {
            let id = string(plugin, "id")?;
            let name = id.split('@').next().unwrap_or(&id).to_owned();
            Some(Plugin {
                name,
                version: string(plugin, "version").unwrap_or_default(),
                description: String::new(),
                enabled: plugin
                    .get("enabled")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                id,
            })
        })
        .collect()
}

/// `claude mcp list`: a health header, then `name: target - status` per server.
pub(crate) fn parse_mcp_list(text: &str) -> Vec<Server> {
    text.lines()
        .filter_map(|line| {
            let (name, rest) = line.split_once(": ")?;
            let (target, status) = rest.rsplit_once(" - ")?;
            let name = name.trim();
            if name.is_empty() {
                return None;
            }
            Some(Server {
                name: name.to_owned(),
                target: target.trim().to_owned(),
                status: server_status(status),
            })
        })
        .take(MAX_ROWS)
        .collect()
}

fn server_status(text: &str) -> ServerStatus {
    let text = text.trim();
    if text.contains("Connected") {
        ServerStatus::Connected
    } else if text.contains("Needs authentication") {
        ServerStatus::NeedsAuth
    } else if text.contains("Failed") {
        ServerStatus::Failed
    } else {
        ServerStatus::Unknown
    }
}

/// `name` and `description` from the `---` block that starts `text`. A file
/// without a `name` is not a skill or agent, so it gives nothing.
pub(crate) fn front_matter(text: &str) -> Option<Entry> {
    let body = text
        .strip_prefix("---\n")
        .or_else(|| text.strip_prefix("---\r\n"))?;
    let end = body.find("\n---")?;
    let block = &body[..end];
    let field = |key: &str| {
        block.lines().find_map(|line| {
            let value = line.strip_prefix(key)?.strip_prefix(':')?;
            Some(value.trim().trim_matches(['"', '\'']).to_owned())
        })
    };
    let name = field("name").filter(|name| !name.is_empty())?;
    Some(Entry {
        name,
        description: clip(&field("description").unwrap_or_default()),
    })
}

fn string(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

fn clip(text: &str) -> String {
    text.chars().take(DESCRIPTION_LIMIT).collect()
}
