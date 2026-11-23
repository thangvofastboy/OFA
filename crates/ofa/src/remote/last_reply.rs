//! The last thing a Claude Code agent said, for a phone that reads it aloud.
//! Herdr names the agent's session (`agent_session` of `pane.get`); the words
//! come from that session's transcript under `~/.claude/projects`. Runs on the
//! HTTP threads, never the UI thread: it opens a file.
//!
//! The transcript is another program's file with no stable contract, and its
//! text is untrusted. The session id is checked before it is joined to a path,
//! the file must resolve inside the projects folder (a symlink out of it is
//! refused), only a bounded tail is read, lines that do not parse are skipped,
//! and the answer has its control characters removed and its length clipped.
use super::api::Failure;
use serde_json::Value;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

/// How much of the end of a transcript is read. One line (a tool result, an
/// API blob) is a few hundred KiB at most, and the reply sits near the end.
const TAIL: u64 = 1024 * 1024;
/// The longest text sent, in bytes, cut at a character boundary.
pub(super) const MAX_TEXT: usize = 2 * 1024;
/// Claude Code's session ids are UUIDs; anything longer is not one.
const MAX_SESSION_ID: usize = 64;
const MAX_STAMP: usize = 40;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("The session id is not one Claude Code makes")]
    BadId,
    #[error("The agent is not Claude Code")]
    NotClaude,
    #[error("The session has no transcript on this machine")]
    NoTranscript,
    #[error("The agent has not replied to the last prompt")]
    NoReply,
    #[error("The transcript is outside the Claude projects folder")]
    Outside,
    #[error("Cannot read the transcript {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
}

impl Error {
    /// Whether the agent simply has nothing to read, as opposed to a file
    /// that exists and could not be read.
    pub(super) fn is_absent(&self) -> bool {
        !matches!(self, Self::Read { .. })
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

/// How Herdr names an agent's session.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Session {
    Id(String),
    Path(PathBuf),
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

/// The Claude session of a `pane.get` pane object.
pub(super) fn session_of(pane: &Value) -> Result<Session, Error> {
    let session = &pane["agent_session"];
    if session["agent"].as_str() != Some("claude") {
        return Err(Error::NotClaude);
    }
    let value = session["value"].as_str().ok_or(Error::NoTranscript)?;
    match session["kind"].as_str() {
        Some("id") => Ok(Session::Id(value.to_owned())),
        Some("path") => Ok(Session::Path(PathBuf::from(value))),
        _ => Err(Error::NoTranscript),
    }
}

/// The most claude-swap profile folders looked in.
const MAX_PROFILES: usize = 64;

/// The folders a transcript may be read from: Claude Code's own `projects`
/// folders (`claude`, as the cost scan finds them) and each claude-swap
/// profile's session folder, which an agent started under that profile
/// writes to as its `CLAUDE_CONFIG_DIR`.
pub(super) fn allowed_roots(claude: Vec<PathBuf>, home: &Path) -> Vec<PathBuf> {
    let sessions = crate::claude_swap::profiles_dir(home).join(".sessions");
    let mut roots = claude;
    if let Ok(profiles) = std::fs::read_dir(sessions) {
        roots.extend(
            profiles
                .flatten()
                .take(MAX_PROFILES)
                .map(|profile| profile.path().join("projects")),
        );
    }
    roots
}

/// The last reply of `session`, read under one of `roots`.
pub(super) fn read(roots: &[PathBuf], session: &Session) -> Result<LastReply, Error> {
    let path = find(roots, session)?;
    let bytes = tail(&path)?;
    parse(&bytes).ok_or(Error::NoReply)
}

/// The session's transcript, resolved: it exists, is a regular `.jsonl` file,
/// and lies inside one of `roots` once every symlink is followed.
fn find(roots: &[PathBuf], session: &Session) -> Result<PathBuf, Error> {
    let roots: Vec<PathBuf> = roots
        .iter()
        .filter_map(|root| root.canonicalize().ok())
        .collect();
    if roots.is_empty() {
        return Err(Error::NoTranscript);
    }
    let candidate = match session {
        Session::Path(path) => path.clone(),
        Session::Id(id) => {
            if id.is_empty()
                || id.len() > MAX_SESSION_ID
                || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            {
                return Err(Error::BadId);
            }
            let name = format!("{id}.jsonl");
            roots
                .iter()
                .filter_map(|root| std::fs::read_dir(root).ok())
                .flat_map(|projects| projects.flatten())
                .map(|project| project.path().join(&name))
                .find(|path| path.exists())
                .ok_or(Error::NoTranscript)?
        }
    };
    let resolved = candidate.canonicalize().map_err(|_| Error::NoTranscript)?;
    if !roots.iter().any(|root| resolved.starts_with(root)) {
        return Err(Error::Outside);
    }
    if !resolved.is_file() || resolved.extension().is_none_or(|ext| ext != "jsonl") {
        return Err(Error::NoTranscript);
    }
    Ok(resolved)
}

/// Whether `file`, just opened from `resolved`, is still what `resolved`
/// names: not swapped for a symlink or another file since it was resolved.
#[cfg(unix)]
fn is_same_file(file: &File, resolved: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (file.metadata(), std::fs::symlink_metadata(resolved)) {
        (Ok(opened), Ok(named)) => {
            named.is_file() && opened.dev() == named.dev() && opened.ino() == named.ino()
        }
        _ => false,
    }
}

#[cfg(not(unix))]
fn is_same_file(file: &File, resolved: &Path) -> bool {
    std::fs::symlink_metadata(resolved).is_ok_and(|named| named.is_file())
        && file.metadata().is_ok_and(|opened| opened.is_file())
}

/// The last [`TAIL`] bytes of the file, from the start of a line: a cut
/// first line is dropped. Bytes, not text, as the cut may fall inside a
/// character.
pub(super) fn tail(path: &Path) -> Result<Vec<u8>, Error> {
    let read = |source| Error::Read {
        path: path.to_owned(),
        source,
    };
    let mut file = File::open(path).map_err(read)?;
    if !is_same_file(&file, path) {
        return Err(Error::Outside);
    }
    let len = file.metadata().map_err(read)?.len();
    let start = len.saturating_sub(TAIL);
    file.seek(SeekFrom::Start(start)).map_err(read)?;
    let mut bytes = Vec::new();
    file.take(TAIL).read_to_end(&mut bytes).map_err(read)?;
    if start > 0 {
        let from = bytes
            .iter()
            .position(|b| *b == b'\n')
            .map_or(bytes.len(), |at| at + 1);
        bytes.drain(..from);
    }
    Ok(bytes)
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
fn clip(mut text: String) -> (String, bool) {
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
