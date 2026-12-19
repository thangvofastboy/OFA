//! The last thing a Claude Code agent said, for a phone that reads it aloud.
//! Herdr names the agent's session (`agent_session` of `pane.get`); the words
//! come from that session's transcript under `~/.claude/projects`. Runs on the
//! HTTP threads, never the UI thread: it opens a file.
//!
//! The transcript is another program's file with no stable contract, and its
//! text is untrusted. `claude_session::locate` finds it (the session id
//! checked before it is joined to a path, a symlink out of the projects
//! folders refused) and reads only a bounded tail; lines that do not parse
//! are skipped, and the answer has its control characters removed and its
//! length clipped.
use super::{api::Failure, chat::antigravity};
use crate::claude_session::{self, Root, Session, locate};
use serde_json::Value;
use std::path::Path;

/// How much of the end of a transcript is read. One line (a tool result, an
/// API blob) is a few hundred KiB at most, and the reply sits near the end.
const TAIL: u64 = 1024 * 1024;
/// The longest text sent, in bytes, cut at a character boundary.
pub(super) const MAX_TEXT: usize = 2 * 1024;
const MAX_STAMP: usize = 40;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error(transparent)]
    Locate(#[from] claude_session::Error),
    #[error("The agent has not replied to the last prompt")]
    NoReply,
}

impl Error {
    /// Whether the agent simply has nothing to read, as opposed to a file
    /// that exists and could not be read.
    pub(super) fn is_absent(&self) -> bool {
        use claude_session::Error as Locate;
        matches!(
            self,
            Self::NoReply
                | Self::Locate(
                    Locate::BadId | Locate::NotClaude | Locate::NoTranscript | Locate::Outside
                )
        )
    }
}

/// What the phone is told of a read: nothing to read is no reply, and a
/// transcript that could not be read is a refusal, not a timeout. Its path
/// stays on this machine.
pub(super) fn answer(read: Result<LastReply, Error>) -> Result<Option<LastReply>, Failure> {
    match read {
        Ok(reply) => Ok(Some(reply)),
        Err(error) if error.is_absent() => Ok(None),
        Err(_) => Err(Failure::Refused(
            "Cannot read the agent's transcript".to_owned(),
        )),
    }
}

/// The last reply of an agent, as the phone gets it.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct LastReply {
    /// Names the reply, so the phone does not speak one twice.
    pub(crate) id: String,
    /// Whether `text` was cut at [`MAX_TEXT`].
    pub(crate) truncated: bool,
    /// The reply's text: no control characters except newlines.
    pub(crate) text: String,
    /// When the transcript recorded it, as written there (RFC 3339).
    pub(crate) timestamp: String,
}

/// The last reply of `session`, read under one of `roots`.
pub(super) fn read(roots: &[Root], session: &Session) -> Result<LastReply, Error> {
    let located = locate::find(roots, session)?;
    let bytes = locate::tail(&located.transcript, TAIL)?;
    parse(&bytes).ok_or(Error::NoReply)
}

/// The last reply of `pane`, supporting both Claude Code and Antigravity CLI.
pub(super) fn read_pane(
    pane: &Value,
    claude_roots: &[Root],
    home: &Path,
) -> Result<LastReply, Error> {
    match claude_session::session_of(pane) {
        Ok(session) => read(claude_roots, &session),
        Err(claude_session::Error::NotClaude) => antigravity::read_last_reply(home, pane),
        Err(err) => Err(err.into()),
    }
}

/// The text of the last main-thread assistant reply after the last prompt,
/// from transcript lines. A line that is not JSON, or not a shape known here,
/// is skipped.
pub(super) fn parse(bytes: &[u8]) -> Option<LastReply> {
    for line in bytes.rsplit(|b| *b == b'\n') {
        let Ok(line) = serde_json::from_slice::<Value>(line) else {
            continue;
        };
        if line["isSidechain"].as_bool() == Some(true) {
            continue;
        }
        match line["type"].as_str() {
            // The agent has not answered this prompt in text yet.
            Some("user") if is_prompt(&line) => return None,
            Some("assistant") if !is_error(&line) => {
                if let Some(reply) = reply(&line) {
                    return Some(reply);
                }
            }
            _ => {}
        }
    }
    None
}

/// A prompt the user typed: not a tool result Claude Code sends back as a
/// user line, nor a message it injects (`isMeta`, or a finished background
/// task's `<task-notification>`).
fn is_prompt(line: &Value) -> bool {
    if line["isMeta"].as_bool() == Some(true) {
        return false;
    }
    match &line["message"]["content"] {
        Value::String(text) => !text.trim_start().starts_with("<task-notification>"),
        Value::Array(blocks) => blocks.iter().any(|block| block["type"] == "text"),
        _ => false,
    }
}

/// A synthetic line Claude Code writes for an API failure, not words the
/// agent said.
fn is_error(line: &Value) -> bool {
    line["isApiErrorMessage"].as_bool() == Some(true)
        || line["message"]["model"].as_str() == Some("<synthetic>")
}

fn reply(line: &Value) -> Option<LastReply> {
    let text = match &line["message"]["content"] {
        Value::String(text) => clean(text),
        Value::Array(blocks) => {
            let parts: Vec<String> = blocks
                .iter()
                .filter(|block| block["type"] == "text")
                .filter_map(|block| block["text"].as_str())
                .map(clean)
                .filter(|text| !text.is_empty())
                .collect();
            parts.join("\n\n")
        }
        _ => return None,
    };
    if text.is_empty() {
        return None;
    }
    let (text, truncated) = clip(text);
    let id = line["uuid"]
        .as_str()
        .or_else(|| line["message"]["id"].as_str())?;
    let stamp = |value: &str| -> String {
        value
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_STAMP)
            .collect()
    };
    Some(LastReply {
        id: stamp(id),
        text,
        timestamp: stamp(line["timestamp"].as_str().unwrap_or_default()),
        truncated,
    })
}

/// `text` without control characters: a newline stays, a tab becomes a space,
/// and every other one (ESC, CR, C1) goes, so nothing a transcript holds
/// reaches the phone as a terminal command. Trimmed.
fn clean(text: &str) -> String {
    let kept: String = text
        .chars()
        .filter_map(|c| match c {
            '\n' => Some('\n'),
            '\t' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect();
    kept.trim().to_owned()
}

/// `text` cut to [`MAX_TEXT`] bytes at a character boundary, and whether it was.
pub(super) fn clip(mut text: String) -> (String, bool) {
    if text.len() <= MAX_TEXT {
        return (text, false);
    }
    let mut end = MAX_TEXT;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    (text.trim_end().to_owned(), true)
}
