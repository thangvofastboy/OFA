//! Incremental readers of agent transcripts: Claude Code's
//! `~/.claude/projects/**/*.jsonl` and Codex's `~/.codex/sessions/**/*.jsonl`.
//! Each read resumes at the transcript's cursor (path, byte offset, and
//! modification time), takes whole lines only, and is bounded in bytes, so a
//! transcript being written or a huge history is read a slice per tick.
//!
//! Transcript lines are untrusted: anything unparsable or of an unexpected
//! shape is skipped and counted, never fatal.
mod claude;
mod codex;

use super::{Error, Result};
use crate::ledger::{Cursor, Tokens};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    time::UNIX_EPOCH,
};

/// The deepest directory level searched below a transcript root: Codex
/// nests `YYYY/MM/DD`, Claude Code `project/session/subagents`.
const MAX_DEPTH: usize = 5;

/// Which agent wrote a transcript.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Source {
    Claude,
    Codex,
}

impl Source {
    /// The name samples are stored under.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Claude => "claude",
            Self::Codex => "codex",
        }
    }
}

/// A transcript on disk, as the last listing saw it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Transcript {
    pub(crate) source: Source,
    pub(crate) path: PathBuf,
    pub(crate) len: u64,
    /// Milliseconds since the epoch.
    pub(crate) modified: Option<i64>,
}

impl Transcript {
    /// Whether `cursor` is behind what is on disk.
    pub(crate) fn changed_since(&self, cursor: Option<&Cursor>) -> bool {
        cursor.is_none_or(|cursor| cursor.offset != self.len || cursor.modified_at != self.modified)
    }
}

/// What a format carries from one line to the next, kept in the cursor.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct LineState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) cwd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) session: Option<String>,
    /// Codex's running totals, so a repeated total adds nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) totals: Option<codex::Counts>,
    /// The read stopped inside a line longer than a whole read, whose rest
    /// is skipped.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub(crate) skipping: bool,
}

/// One model response's use, as a transcript line reports it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Usage {
    pub(crate) dedupe_key: String,
    pub(crate) at: Option<DateTime<Utc>>,
    pub(crate) model: String,
    pub(crate) cwd: Option<String>,
    pub(crate) tokens: Tokens,
}

/// What one line held.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Line {
    Usage(Usage),
    /// Valid, but nothing to count.
    Other,
    /// Not JSON, or an expected record of the wrong shape.
    Invalid,
}

/// One bounded read of a transcript.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Chunk {
    pub(crate) cursor: Cursor,
    pub(crate) usage: Vec<Usage>,
    pub(crate) skipped: u64,
    pub(crate) bytes: u64,
}

/// Every transcript under `root` written by `source`, at most `limit`.
/// Symbolic links are not followed. A missing root has none.
pub(crate) fn list(source: Source, root: &Path, limit: usize, found: &mut Vec<Transcript>) {
    let mut pending = vec![(root.to_owned(), 0)];
    while let Some((dir, depth)) = pending.pop() {
        let Ok(entries) = fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            if found.len() >= limit {
                return;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                if depth < MAX_DEPTH {
                    pending.push((path, depth + 1));
                }
            } else if kind.is_file() && path.extension().is_some_and(|ext| ext == "jsonl") {
                let Ok(metadata) = entry.metadata() else {
                    continue;
                };
                found.push(Transcript {
                    source,
                    path,
                    len: metadata.len(),
                    modified: modified_millis(&metadata),
                });
            }
        }
    }
}

fn modified_millis(metadata: &fs::Metadata) -> Option<i64> {
    let since = metadata.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    i64::try_from(since.as_millis()).ok()
}

/// Reads at most `limit` bytes of `transcript` past `cursor`. A file that
/// shrank, such as one rewritten, is read again from its start.
pub(crate) fn read(transcript: &Transcript, cursor: Option<&Cursor>, limit: u64) -> Result<Chunk> {
    let (start, state) = resume(transcript, cursor);
    let fail = |source| Error::Read {
        path: transcript.path.clone(),
        source,
    };
    let mut file = fs::File::open(&transcript.path).map_err(fail)?;
    file.seek(SeekFrom::Start(start)).map_err(fail)?;
    let mut buffer = Vec::new();
    file.take(limit).read_to_end(&mut buffer).map_err(fail)?;
    parse(transcript, "", start, state, &buffer, limit)
}

/// Where a read of `transcript` past `cursor` starts, and the state its
/// lines carry over: the start of a file that shrank, or never read.
pub(crate) fn resume(transcript: &Transcript, cursor: Option<&Cursor>) -> (u64, LineState) {
    match cursor {
        Some(cursor) if cursor.offset <= transcript.len => (
            cursor.offset,
            cursor
                .state
                .as_deref()
                .and_then(|state| serde_json::from_str(state).ok())
                .unwrap_or_default(),
        ),
        _ => (0, LineState::default()),
    }
}

/// The whole lines of `buffer`, the bytes of `transcript` from `start` read
/// with at most `limit`, wherever they were read: on this machine, or
/// fetched from another host. `origin` prefixes the keys of lines no
/// response id names, so two hosts' files at one path stay apart.
pub(crate) fn parse(
    transcript: &Transcript,
    origin: &str,
    start: u64,
    mut state: LineState,
    buffer: &[u8],
    limit: u64,
) -> Result<Chunk> {
    let mut read = Chunk::default();
    let mut consumed = 0;
    let file_time = transcript
        .modified
        .and_then(DateTime::from_timestamp_millis);
    while let Some(end) = buffer[consumed..].iter().position(|byte| *byte == b'\n') {
        let line = &buffer[consumed..consumed + end];
        let offset = start + consumed as u64;
        consumed += end + 1;
        if std::mem::take(&mut state.skipping) {
            continue;
        }
        let line = trim(line);
        if line.is_empty() {
            continue;
        }
        let parsed = match transcript.source {
            Source::Claude => claude::line(line, &mut state),
            Source::Codex => codex::line(line, &mut state),
        };
        match parsed {
            Line::Usage(mut usage) => {
                if usage.dedupe_key.is_empty() {
                    usage.dedupe_key = format!(
                        "{origin}{}:{}:{offset}",
                        transcript.source.name(),
                        transcript.path.display()
                    );
                }
                usage.at = usage.at.or(file_time);
                read.usage.push(usage);
            }
            Line::Other => {}
            Line::Invalid => read.skipped += 1,
        }
    }
    // A whole read without a line break is one line too long to keep: skip
    // it, and its rest on the next read.
    if consumed == 0 && buffer.len() as u64 == limit && limit > 0 {
        if !state.skipping {
            read.skipped += 1;
        }
        state.skipping = true;
        consumed = buffer.len();
    }
    read.bytes = consumed as u64;
    let offset = start + consumed as u64;
    read.cursor = Cursor {
        offset,
        // Only a transcript read to its end is up to date; otherwise the
        // next tick reads on even if the file did not change.
        modified_at: transcript.modified.filter(|_| offset == transcript.len),
        state: Some(serde_json::to_string(&state).map_err(Error::EncodeState)?),
    };
    Ok(read)
}

fn trim(line: &[u8]) -> &[u8] {
    line.strip_suffix(b"\r").unwrap_or(line)
}

/// An RFC 3339 time, as both formats write `timestamp`.
fn timestamp(text: Option<&str>) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(text?.trim())
        .ok()
        .map(|at| at.to_utc())
}

/// Whether `line` mentions `needle`, checked before parsing so the many
/// lines holding only conversation text cost a byte search.
fn mentions(line: &[u8], needle: &[u8]) -> bool {
    line.windows(needle.len()).any(|window| window == needle)
}
