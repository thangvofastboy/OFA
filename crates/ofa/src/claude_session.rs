//! The Claude Code session a pane runs, as the Claude session drawer and
//! `ofa claude` show it: which transcript and config folder it uses, how much
//! of its context window the last reply held and an estimated split of it,
//! the MCP servers configured for it, and what it does beside its
//! conversation: its plan, sub-agents, background shells and changed files.
//!
//! Everything here reads this computer's files, off the UI thread, within
//! fixed bounds. The transcript and Claude Code's state file are other
//! programs' files with no stable contract: lines that do not parse are
//! skipped, and only names, sizes, token counts and clipped activity labels
//! leave this module, never message text, environment values, headers or
//! account fields.
//! `.credentials.json` and claude-swap's `<profile>.json` are never opened.

pub(crate) mod activity;
pub(crate) mod config_dir;
pub(crate) mod connectors;
pub(crate) mod context;
pub(crate) mod environ;
pub(crate) mod gather;
pub(crate) mod launches;
pub(crate) mod locate;
pub(crate) mod memory;
#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
pub(crate) mod window_size;

pub(crate) use locate::{Root, Session, allowed_roots, session_of};

use crate::pull_request::Origin;
use std::path::PathBuf;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("The session id is not one Claude Code makes")]
    BadId,
    #[error(transparent)]
    Extensions(#[from] crate::extensions::Error),
    #[error("The agent is not Claude Code")]
    NotClaude,
    #[error(
        "Claude session details read this computer's files; this window shows another computer"
    )]
    NotLocal,
    #[error("The session has no transcript on this machine")]
    NoTranscript,
    #[error("The transcript is outside the Claude projects folder")]
    Outside,
    #[error("Cannot understand {}", path.display())]
    Parse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
    #[error("Cannot read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{} is larger than {limit} bytes", path.display())]
    TooLarge { path: PathBuf, limit: u64 },
    // keep-sorted end
}

pub type Result<T> = std::result::Result<T, Error>;

/// Refuses a window that does not show this computer's own Herdr session:
/// every read here is of this computer's files, so for an SSH window they
/// would describe the wrong machine.
pub(crate) fn require_local(origin: Option<&Origin>) -> Result<()> {
    match origin {
        Some(Origin::Local) => Ok(()),
        _ => Err(Error::NotLocal),
    }
}
