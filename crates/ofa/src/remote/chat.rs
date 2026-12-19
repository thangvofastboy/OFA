//! Reading an agent's Claude Code transcript as a structured chat feed for
//! the phone's Chat interface. Runs on the HTTP thread, never the UI thread.
//!
//! Uses `claude_session::locate` to verify the session path is inside allowed
//! roots, reads at most [`TAIL`] bytes, strips control/bidi characters, and
//! caps both message count and text length.

use super::{api::Failure, last_reply::Error};
use crate::{
    claude_session::{self, Root, Session, locate},
    notifications::unsafe_char,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::{HashMap, VecDeque},
    path::Path,
};

pub(crate) mod antigravity;

const TAIL: u64 = 1024 * 1024;
const MAX_MESSAGES: usize = 60;
const MAX_CHARS: usize = 4_096;
const MAX_DETAIL: usize = 160;
const MAX_TOOL_NAME: usize = 60;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ChatEntry {
    User {
        text: String,
    },
    Assistant {
        text: String,
    },
    Tool {
        name: String,
        detail: String,
        outcome: &'static str,
    },
    Note {
        text: String,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChatFeed {
    pub(crate) revision: String,
    pub(crate) messages: Vec<ChatEntry>,
}

impl ChatFeed {
    pub(crate) fn to_json(&self) -> Value {
        let messages: Vec<Value> = self
            .messages
            .iter()
            .map(|entry| match entry {
                ChatEntry::User { text } => json!({ "kind": "user", "text": text }),
                ChatEntry::Assistant { text } => json!({ "kind": "assistant", "text": text }),
                ChatEntry::Tool {
                    name,
                    detail,
                    outcome,
                } => json!({
                    "kind": "tool",
                    "name": name,
                    "detail": detail,
                    "outcome": outcome,
                }),
                ChatEntry::Note { text } => json!({ "kind": "note", "text": text }),
            })
            .collect();
        json!({
            "unchanged": false,
            "revision": self.revision,
            "messages": messages,
        })
    }
}

pub(super) fn answer(read: Result<ChatFeed, Error>) -> Result<Option<ChatFeed>, Failure> {
    match read {
        Ok(feed) => Ok(Some(feed)),
        Err(error) if error.is_absent() => Ok(None),
        Err(_) => Err(Failure::Refused(
            "Cannot read the agent's transcript".to_owned(),
        )),
    }
}

pub(super) fn read(roots: &[Root], session: &Session) -> Result<ChatFeed, Error> {
    let located = locate::find(roots, session)?;
    let bytes = locate::tail(&located.transcript, TAIL)?;
    Ok(parse(&bytes))
}

pub(crate) fn read_pane(
    pane: &Value,
    claude_roots: &[Root],
    home: &Path,
) -> Result<ChatFeed, Error> {
    match claude_session::session_of(pane) {
        Ok(session) => read(claude_roots, &session),
        Err(claude_session::Error::NotClaude) => antigravity::read_feed(home, pane),
        Err(err) => Err(err.into()),
    }
}

#[derive(Deserialize)]
struct Record {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(rename = "isSidechain", default)]
    sidechain: bool,
    #[serde(rename = "isMeta", default)]
    meta: bool,
    #[serde(rename = "isApiErrorMessage", default)]
    api_error: bool,
    message: Option<Body>,
}

#[derive(Deserialize)]
struct Body {
    id: Option<String>,
    model: Option<String>,
    content: Option<Value>,
}

fn clean(text: &str, limit: usize) -> String {
    let mut kept: String = text
        .chars()
        .map(|c| if c == '\t' { ' ' } else { c })
        .filter(|c| *c == '\n' || !unsafe_char(*c))
        .take(limit + 1)
        .collect();
    if kept.chars().count() > limit {
        kept = kept.chars().take(limit).collect();
        kept.push('\u{2026}');
    }
    kept.trim().to_owned()
}

fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    Some(&text[start..end])
}

fn user_text(text: &str) -> Option<ChatEntry> {
    let trimmed = text.trim_start();
    if trimmed.starts_with("<task-notification>") {
        return None;
    }
    if let Some(name) = between(trimmed, "command-name") {
        let args = between(trimmed, "command-args").unwrap_or_default();
        let note = clean(&format!("{name} {args}"), MAX_DETAIL);
        return (!note.is_empty()).then_some(ChatEntry::Note { text: note });
    }
    if trimmed.starts_with('<') {
        return None;
    }
    if trimmed.starts_with("[Request interrupted") {
        let note = clean(trimmed.trim_matches(['[', ']']), MAX_DETAIL);
        return (!note.is_empty()).then_some(ChatEntry::Note { text: note });
    }
    let text = clean(text, MAX_CHARS);
    (!text.is_empty()).then_some(ChatEntry::User { text })
}

fn tool_summary(input: &Value) -> String {
    const FIELDS: [&str; 8] = [
        "command",
        "file_path",
        "path",
        "pattern",
        "url",
        "query",
        "description",
        "prompt",
    ];
    let text = FIELDS
        .iter()
        .find_map(|field| input.get(field).and_then(Value::as_str))
        .unwrap_or_default();
    clean(text.lines().next().unwrap_or_default(), MAX_DETAIL)
}

#[derive(Default)]
struct Builder {
    entries: VecDeque<ChatEntry>,
    tools: HashMap<String, u64>,
    pushed: u64,
    reply_id: Option<String>,
}

impl Builder {
    fn push(&mut self, entry: ChatEntry) {
        self.entries.push_back(entry);
        self.pushed += 1;
        if self.entries.len() > MAX_MESSAGES {
            self.entries.pop_front();
        }
    }

    fn pushed_mut(&mut self, pushed: u64) -> Option<&mut ChatEntry> {
        let dropped = self.pushed.saturating_sub(self.entries.len() as u64);
        let index = pushed.checked_sub(dropped)?;
        self.entries.get_mut(usize::try_from(index).ok()?)
    }

    fn push_returning_index(&mut self, entry: ChatEntry) -> u64 {
        let index = self.pushed;
        self.push(entry);
        index
    }

    fn set_tool_outcome(&mut self, pushed: u64, next: &'static str) {
        if let Some(ChatEntry::Tool { outcome, .. }) = self.pushed_mut(pushed) {
            *outcome = next;
        }
    }

    fn into_vec(self) -> Vec<ChatEntry> {
        self.entries.into_iter().collect()
    }

    fn push_user(&mut self, body: Body) {
        self.reply_id = None;
        match body.content {
            Some(Value::String(text)) => {
                if let Some(entry) = user_text(&text) {
                    self.push(entry);
                }
            }
            Some(Value::Array(blocks)) => {
                for block in blocks {
                    match block.get("type").and_then(Value::as_str) {
                        Some("text") => {
                            let text = block
                                .get("text")
                                .and_then(Value::as_str)
                                .unwrap_or_default();
                            if let Some(entry) = user_text(text) {
                                self.push(entry);
                            }
                        }
                        Some("tool_result") => self.apply_tool_result(&block),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn apply_tool_result(&mut self, block: &Value) {
        let Some(id) = block.get("tool_use_id").and_then(Value::as_str) else {
            return;
        };
        let Some(pushed) = self.tools.remove(id) else {
            return;
        };
        let failed = block
            .get("is_error")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if let Some(ChatEntry::Tool { outcome, .. }) = self.pushed_mut(pushed) {
            *outcome = if failed { "failed" } else { "done" };
        }
    }

    fn push_assistant(&mut self, body: Body) {
        if body.model.as_deref() == Some("<synthetic>") {
            return;
        }
        match body.content {
            Some(Value::String(text)) => {
                let text = clean(&text, MAX_CHARS);
                if !text.is_empty() {
                    self.push_assistant_text(body.id, text);
                }
            }
            Some(Value::Array(blocks)) => {
                for block in blocks {
                    match block.get("type").and_then(Value::as_str) {
                        Some("text") => {
                            let text = clean(
                                block
                                    .get("text")
                                    .and_then(Value::as_str)
                                    .unwrap_or_default(),
                                MAX_CHARS,
                            );
                            if !text.is_empty() {
                                self.push_assistant_text(body.id.clone(), text);
                            }
                        }
                        Some("tool_use") => {
                            let name = clean(
                                block.get("name").and_then(Value::as_str).unwrap_or("tool"),
                                MAX_TOOL_NAME,
                            );
                            let detail = block.get("input").map(tool_summary).unwrap_or_default();
                            self.push(ChatEntry::Tool {
                                name,
                                detail,
                                outcome: "running",
                            });
                            if let Some(id) = block.get("id").and_then(Value::as_str) {
                                self.tools.insert(id.to_owned(), self.pushed - 1);
                            }
                            self.reply_id = None;
                        }
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn push_assistant_text(&mut self, id: Option<String>, text: String) {
        let same = id.is_some() && self.reply_id == id;
        match self.entries.back_mut() {
            Some(ChatEntry::Assistant { text: last }) if same => {
                if last.chars().count() < MAX_CHARS {
                    last.push_str("\n\n");
                    last.push_str(&text);
                    if last.chars().count() > MAX_CHARS {
                        *last = clean(last, MAX_CHARS);
                    }
                }
            }
            _ => self.push(ChatEntry::Assistant { text }),
        }
        self.reply_id = id;
    }
}

pub(super) fn parse(bytes: &[u8]) -> ChatFeed {
    let mut builder = Builder::default();
    for line in bytes.split(|b| *b == b'\n') {
        let Ok(record) = serde_json::from_slice::<Record>(line) else {
            continue;
        };
        if record.sidechain || record.api_error {
            continue;
        }
        let Some(body) = record.message else {
            continue;
        };
        match record.kind.as_deref() {
            Some("user") if !record.meta => builder.push_user(body),
            Some("assistant") => builder.push_assistant(body),
            _ => {}
        }
    }
    let digest = Sha256::digest(bytes);
    let prefix: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    let revision = format!("{prefix}-{}", bytes.len());
    ChatFeed {
        revision,
        messages: builder.entries.into_iter().collect(),
    }
}
