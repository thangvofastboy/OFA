//! Reading an Antigravity CLI (`agy`) transcript for mobile Chat & Read Aloud.
//! Runs on the HTTP thread, never the UI thread.
//!
//! Confines reads strictly to `<home>/.gemini/antigravity-cli/brain/<id>/.system_generated/logs/transcript.jsonl`,
//! reading at most `TAIL` bytes and sanitizing all untrusted text.

use super::{Builder, ChatEntry, ChatFeed, MAX_CHARS, MAX_DETAIL, MAX_TOOL_NAME, clean};
use crate::claude_session::{self, locate};
use crate::remote::last_reply::{Error as ReplyError, LastReply, clip};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
};

const TAIL: u64 = 1024 * 1024;
const MAX_ID_LEN: usize = 128;
const MAX_STAMP: usize = 40;

#[derive(Deserialize)]
struct AgyRecord {
    #[serde(default)]
    step_index: Option<u64>,
    #[serde(default)]
    source: Option<String>,
    #[serde(rename = "type", default)]
    kind: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    tool_calls: Option<Vec<AgyToolCall>>,
    #[serde(default)]
    exit_code: Option<i64>,
    #[serde(default)]
    error: Option<String>,
}

#[derive(Deserialize)]
struct AgyToolCall {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    args: Option<Value>,
}

pub(crate) fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID_LEN
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub(super) fn session_id_of(pane: &Value) -> Result<Option<String>, ReplyError> {
    let session = &pane["agent_session"];
    let session_agent = session["agent"].as_str().unwrap_or_default();
    let pane_agent = pane["agent"].as_str().unwrap_or_default();
    let source = session["source"].as_str().unwrap_or_default();
    let is_agy = session_agent == "agy"
        || session_agent == "antigravity"
        || source == "herdr:antigravity_cli"
        || pane_agent == "agy"
        || pane_agent == "antigravity";
    if !is_agy {
        return Ok(None);
    }
    let Some(id) = session["value"].as_str() else {
        return Err(claude_session::Error::NoTranscript.into());
    };
    if !is_valid_id(id) {
        return Err(claude_session::Error::BadId.into());
    }
    Ok(Some(id.to_owned()))
}

pub(super) fn locate_transcript(home: &Path, id: &str) -> Result<PathBuf, ReplyError> {
    if !is_valid_id(id) {
        return Err(claude_session::Error::BadId.into());
    }
    let brain_root = home.join(".gemini").join("antigravity-cli").join("brain");
    let Ok(canonical_root) = brain_root.canonicalize() else {
        return Err(claude_session::Error::NoTranscript.into());
    };
    let candidate = canonical_root
        .join(id)
        .join(".system_generated")
        .join("logs")
        .join("transcript.jsonl");
    let Ok(resolved) = candidate.canonicalize() else {
        return Err(claude_session::Error::NoTranscript.into());
    };
    if !resolved.starts_with(&canonical_root) {
        return Err(claude_session::Error::Outside.into());
    }
    if !resolved.is_file() {
        return Err(claude_session::Error::NoTranscript.into());
    }
    Ok(resolved)
}

pub(super) fn read_feed(home: &Path, pane: &Value) -> Result<ChatFeed, ReplyError> {
    let Some(id) = session_id_of(pane)? else {
        return Err(claude_session::Error::NotClaude.into());
    };
    let path = locate_transcript(home, &id)?;
    let bytes = locate::tail(&path, TAIL)?;
    Ok(parse(&bytes))
}

pub(crate) fn read_last_reply(home: &Path, pane: &Value) -> Result<LastReply, ReplyError> {
    let Some(id) = session_id_of(pane)? else {
        return Err(claude_session::Error::NotClaude.into());
    };
    let path = locate_transcript(home, &id)?;
    let bytes = locate::tail(&path, TAIL)?;
    parse_last_reply(&bytes).ok_or(ReplyError::NoReply)
}

fn extract_tag<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    Some(&text[start..end])
}

fn strip_tag_block(text: &str, tag: &str) -> String {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let mut out = text.to_owned();
    while let Some(start) = out.find(&open) {
        if let Some(end_rel) = out[start..].find(&close) {
            out.replace_range(start..start + end_rel + close.len(), "");
        } else {
            out.truncate(start);
            break;
        }
    }
    out
}

fn extract_user_text(raw: &str) -> String {
    if let Some(req) = extract_tag(raw, "USER_REQUEST") {
        return clean(req, MAX_CHARS);
    }
    let stripped = strip_tag_block(raw, "ADDITIONAL_METADATA");
    let stripped = strip_tag_block(&stripped, "USER_SETTINGS_CHANGE");
    clean(&stripped, MAX_CHARS)
}

fn unquote_arg(value: &Value) -> Option<String> {
    let raw = match value {
        Value::String(s) => s.trim(),
        Value::Number(n) => return Some(n.to_string()),
        Value::Bool(b) => return Some(b.to_string()),
        _ => return None,
    };
    let unquoted = if let Ok(Value::String(inner)) = serde_json::from_str::<Value>(raw) {
        inner
    } else {
        raw.to_owned()
    };
    let first_line = unquoted.lines().next().unwrap_or_default().trim();
    if first_line.is_empty() {
        None
    } else {
        Some(clean(first_line, MAX_DETAIL))
    }
}

fn agy_tool_detail(args: Option<&Value>) -> String {
    const KEYS: [&str; 10] = [
        "CommandLine",
        "command",
        "Path",
        "path",
        "file_path",
        "Prompt",
        "query",
        "Description",
        "url",
        "Action",
    ];
    let Some(Value::Object(map)) = args else {
        return String::new();
    };
    KEYS.iter()
        .find_map(|key| map.get(*key).and_then(unquote_arg))
        .unwrap_or_default()
}

pub(crate) fn parse(bytes: &[u8]) -> ChatFeed {
    let mut builder = Builder::default();
    let mut running_tools: VecDeque<u64> = VecDeque::new();

    for line in bytes.split(|b| *b == b'\n') {
        let Ok(record) = serde_json::from_slice::<AgyRecord>(line) else {
            continue;
        };
        let source = record.source.as_deref().unwrap_or_default();
        let kind = record.kind.as_deref().unwrap_or_default();

        match (source, kind) {
            ("USER_EXPLICIT", "USER_INPUT") => {
                if let Some(raw) = record.content.as_deref() {
                    let text = extract_user_text(raw);
                    if !text.is_empty() {
                        builder.push(ChatEntry::User { text });
                    }
                }
            }
            ("MODEL", "PLANNER_RESPONSE") => {
                if let Some(raw) = record.content.as_deref() {
                    let text = clean(raw, MAX_CHARS);
                    if !text.is_empty() {
                        builder.push(ChatEntry::Assistant { text });
                    }
                }
                if let Some(calls) = record.tool_calls {
                    for call in calls {
                        let name = clean(call.name.as_deref().unwrap_or("tool"), MAX_TOOL_NAME);
                        let detail = agy_tool_detail(call.args.as_ref());
                        let pushed_idx = builder.push_returning_index(ChatEntry::Tool {
                            name,
                            detail,
                            outcome: "running",
                        });
                        running_tools.push_back(pushed_idx);
                    }
                }
                if record.status.as_deref() == Some("ERROR")
                    && let Some(err) = record.error.as_deref()
                {
                    let note = clean(err, MAX_DETAIL);
                    if !note.is_empty() {
                        builder.push(ChatEntry::Note { text: note });
                    }
                }
            }
            ("MODEL", "GENERIC") => {
                if let Some(idx) = running_tools.pop_front() {
                    let failed = record.status.as_deref() == Some("ERROR")
                        || record.exit_code.is_some_and(|code| code != 0);
                    builder.set_tool_outcome(idx, if failed { "failed" } else { "done" });
                }
            }
            (_, "CHECKPOINT") => {
                builder.push(ChatEntry::Note {
                    text: "Context compacted".to_owned(),
                });
            }
            _ => {}
        }
    }

    let digest = Sha256::digest(bytes);
    let prefix: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    let revision = format!("agy-{prefix}-{}", bytes.len());
    ChatFeed {
        revision,
        messages: builder.into_vec(),
    }
}

pub(crate) fn parse_last_reply(bytes: &[u8]) -> Option<LastReply> {
    for (offset, line) in bytes.rsplit(|b| *b == b'\n').enumerate() {
        let Ok(record) = serde_json::from_slice::<AgyRecord>(line) else {
            continue;
        };
        match (
            record.source.as_deref().unwrap_or_default(),
            record.kind.as_deref().unwrap_or_default(),
        ) {
            ("USER_EXPLICIT", "USER_INPUT") => return None,
            ("MODEL", "PLANNER_RESPONSE") if record.status.as_deref() != Some("ERROR") => {
                let Some(raw) = record.content.as_deref() else {
                    continue;
                };
                let cleaned = clean(raw, MAX_CHARS);
                if cleaned.is_empty() {
                    continue;
                }
                let (text, truncated) = clip(cleaned);
                let id = record
                    .step_index
                    .map(|idx| format!("agy-{idx}"))
                    .unwrap_or_else(|| format!("agy-line-{offset}"));
                let stamp: String = record
                    .created_at
                    .as_deref()
                    .unwrap_or_default()
                    .chars()
                    .filter(|c| !c.is_control())
                    .take(MAX_STAMP)
                    .collect();
                return Some(LastReply {
                    id,
                    truncated,
                    text,
                    timestamp: stamp,
                });
            }
            _ => {}
        }
    }
    None
}
