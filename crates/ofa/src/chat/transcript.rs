//! A Claude Code transcript (`~/.claude/projects/<folder>/<session>.jsonl`)
//! read as a conversation: what the user typed, what the agent answered,
//! and the tools it ran, with each tool's outcome once its result arrives.
//!
//! The file grows while the agent works, so it is read from where the last
//! read stopped, a bounded slice at a time, whole lines only. Its lines are
//! untrusted: one that does not parse, or has an unexpected shape, is
//! skipped. Text is cleaned of control and direction-override characters
//! and bounded before anything draws it.
use super::diff::Diff;
use crate::notifications::unsafe_char;
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::{HashMap, VecDeque},
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

/// Messages kept; the oldest go first.
pub(crate) const MAX_MESSAGES: usize = 400;
/// Bytes read in one go. A longer history is read from its last stretch.
const MAX_READ: u64 = 4 * 1024 * 1024;
/// Characters of one message kept.
const MAX_CHARS: usize = 20_000;
/// Characters of a tool's one-line summary kept.
const MAX_DETAIL: usize = 200;

/// One entry of the conversation.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Message {
    User(String),
    Assistant(String),
    Tool {
        name: String,
        /// What it ran on: a command, a file, a pattern.
        detail: String,
        /// What it changed, for a tool that edits a file.
        diff: Option<Diff>,
        outcome: Outcome,
    },
    /// Something that happened rather than something said: a slash
    /// command, an interruption.
    Note(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
    Running,
    Done,
    Failed,
}

#[derive(Deserialize)]
struct Record {
    #[serde(rename = "type")]
    kind: Option<String>,
    #[serde(rename = "isSidechain", default)]
    sidechain: bool,
    #[serde(rename = "isMeta", default)]
    meta: bool,
    message: Option<Body>,
}

#[derive(Deserialize)]
struct Body {
    id: Option<String>,
    content: Option<Value>,
}

/// `text` as it may be drawn: no control or direction characters but line
/// breaks, at most `limit` characters, trimmed.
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

/// The text between `<tag>` and `</tag>` in `text`.
fn between<'a>(text: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let end = text[start..].find(&close)? + start;
    Some(&text[start..end])
}

/// What a user's text line is: a slash command Claude Code wrapped in its
/// own tags is a note, its other wrappers are not shown, and the rest is
/// what the user typed.
fn user_text(text: &str) -> Option<Message> {
    let trimmed = text.trim_start();
    if let Some(name) = between(trimmed, "command-name") {
        let args = between(trimmed, "command-args").unwrap_or_default();
        return Some(Message::Note(clean(&format!("{name} {args}"), MAX_DETAIL)));
    }
    if trimmed.starts_with('<') {
        return None;
    }
    if trimmed.starts_with("[Request interrupted") {
        return Some(Message::Note(clean(
            trimmed.trim_matches(['[', ']']),
            MAX_DETAIL,
        )));
    }
    let text = clean(text, MAX_CHARS);
    (!text.is_empty()).then_some(Message::User(text))
}

/// One line saying what a tool ran on, from the fields tools commonly take.
fn summary(input: &Value) -> String {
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

/// A conversation read from one transcript, kept current by [`Self::read`].
#[derive(Debug)]
pub(crate) struct Conversation {
    path: PathBuf,
    offset: u64,
    /// The start of a line the last read ended inside.
    partial: Vec<u8>,
    messages: VecDeque<Message>,
    /// Where each running tool's message is, by its `tool_use` id, as a
    /// count of messages pushed, so dropping old ones does not move it.
    tools: HashMap<String, u64>,
    pushed: u64,
    /// The `message.id` the last assistant text came from, to join the
    /// text blocks of one reply.
    reply: Option<String>,
    /// Bumped on every change, so the view redraws only then.
    pub(crate) revision: u64,
}

impl Conversation {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self {
            path,
            offset: 0,
            partial: Vec::new(),
            messages: VecDeque::new(),
            tools: HashMap::new(),
            pushed: 0,
            reply: None,
            revision: 0,
        }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn messages(&self) -> impl ExactSizeIterator<Item = &Message> {
        self.messages.iter()
    }

    /// The number the first message kept was pushed as, which stays its
    /// own as older ones drop.
    pub(crate) fn first(&self) -> u64 {
        self.pushed - self.messages.len() as u64
    }

    /// Reads what was written since the last read. Blocking: call it from a
    /// background task. A file that shrank was replaced and is read again.
    pub(crate) fn read(&mut self) -> std::io::Result<bool> {
        let mut file = File::open(&self.path)?;
        let len = file.metadata()?.len();
        if len < self.offset {
            // Numbers keep counting, so no new message takes an old one's
            // number and the chat's state for it, such as an open diff.
            let pushed = self.pushed;
            *self = Self::new(self.path.clone());
            self.pushed = pushed;
        }
        if len == self.offset {
            return Ok(false);
        }
        // A long history starts at its last stretch, from a whole line.
        let mut skip_partial = false;
        if self.offset == 0 && len > MAX_READ {
            self.offset = len - MAX_READ;
            skip_partial = true;
        }
        file.seek(SeekFrom::Start(self.offset))?;
        let mut bytes = Vec::new();
        file.take(MAX_READ).read_to_end(&mut bytes)?;
        self.offset += bytes.len() as u64;
        let mut start = 0;
        if skip_partial {
            start = bytes
                .iter()
                .position(|b| *b == b'\n')
                .map_or(bytes.len(), |at| at + 1);
        }
        let before = self.revision;
        let mut data = std::mem::take(&mut self.partial);
        data.extend_from_slice(&bytes[start..]);
        let mut lines = data.split(|b| *b == b'\n').peekable();
        while let Some(line) = lines.next() {
            if lines.peek().is_none() {
                // Unfinished: kept for the next read, within reason.
                if line.len() as u64 <= MAX_READ {
                    self.partial = line.to_vec();
                }
                break;
            }
            self.line(line);
        }
        Ok(self.revision != before)
    }

    fn push(&mut self, message: Message) {
        self.messages.push_back(message);
        self.pushed += 1;
        if self.messages.len() > MAX_MESSAGES {
            self.messages.pop_front();
        }
        self.revision += 1;
    }

    /// The message pushed as number `pushed`, if still kept.
    fn pushed_mut(&mut self, pushed: u64) -> Option<&mut Message> {
        let index = pushed.checked_sub(self.first())?;
        self.messages.get_mut(usize::try_from(index).ok()?)
    }

    fn line(&mut self, line: &[u8]) {
        let Ok(record) = serde_json::from_slice::<Record>(line) else {
            return;
        };
        if record.sidechain {
            return;
        }
        let Some(body) = record.message else {
            return;
        };
        match record.kind.as_deref() {
            Some("user") if !record.meta => self.user(body),
            Some("assistant") => self.assistant(body),
            _ => {}
        }
    }

    fn user(&mut self, body: Body) {
        self.reply = None;
        match body.content {
            Some(Value::String(text)) => {
                if let Some(message) = user_text(&text) {
                    self.push(message);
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
                            if let Some(message) = user_text(text) {
                                self.push(message);
                            }
                        }
                        Some("tool_result") => self.tool_result(&block),
                        _ => {}
                    }
                }
            }
            _ => {}
        }
    }

    fn tool_result(&mut self, block: &Value) {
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
        if let Some(Message::Tool { outcome, .. }) = self.pushed_mut(pushed) {
            *outcome = if failed {
                Outcome::Failed
            } else {
                Outcome::Done
            };
            self.revision += 1;
        }
    }

    fn assistant(&mut self, body: Body) {
        let Some(Value::Array(blocks)) = body.content else {
            return;
        };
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
                    if text.is_empty() {
                        continue;
                    }
                    // Claude Code writes each block of one reply on its own
                    // line; text blocks of one reply read as one message.
                    let same = body.id.is_some() && self.reply == body.id;
                    match self.messages.back_mut() {
                        Some(Message::Assistant(last)) if same => {
                            last.push_str("\n\n");
                            last.push_str(&text);
                            self.revision += 1;
                        }
                        _ => self.push(Message::Assistant(text)),
                    }
                    self.reply.clone_from(&body.id);
                }
                Some("tool_use") => {
                    let name = clean(
                        block.get("name").and_then(Value::as_str).unwrap_or("tool"),
                        60,
                    );
                    let input = block.get("input");
                    let detail = input.map(summary).unwrap_or_default();
                    let diff = input.and_then(|input| Diff::of(&name, input));
                    self.push(Message::Tool {
                        name,
                        detail,
                        diff,
                        outcome: Outcome::Running,
                    });
                    if let Some(id) = block.get("id").and_then(Value::as_str) {
                        self.tools.insert(id.to_owned(), self.pushed - 1);
                    }
                    self.reply = None;
                }
                _ => {}
            }
        }
    }
}

/// The folder Claude Code keeps a working directory's sessions in: the
/// directory with each character other than a letter or digit made `-`.
pub(crate) fn project_folder(home: &Path, cwd: &str) -> PathBuf {
    let name: String = cwd
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    home.join(".claude").join("projects").join(name)
}

/// The session last written in `cwd`, if Claude Code ran there. Blocking.
pub(crate) fn newest_session(home: &Path, cwd: &str) -> Option<PathBuf> {
    let folder = project_folder(home, cwd);
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .filter(|entry| {
            entry.path().extension().is_some_and(|ext| ext == "jsonl")
                && entry.file_type().is_ok_and(|kind| kind.is_file())
        })
        .filter_map(|entry| Some((entry.metadata().ok()?.modified().ok()?, entry.path())))
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, path)| path)
}

#[cfg(test)]
mod tests;
