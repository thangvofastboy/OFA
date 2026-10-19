//! The messages agents asked for and what became of each, newest last, kept
//! in one small state file so the user can check what was typed where.
use crate::{notifications::safe_text, state_file};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::{path::PathBuf, sync::Mutex};

pub(crate) const MAX_ENTRIES: usize = 200;
const FILE_LIMIT: u64 = 512 * 1024;
const TEXT_CHARS: usize = 500;

/// Writers take turns, so two appends never drop one another.
static WRITE: Mutex<()> = Mutex::new(());

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Outcome {
    /// Typed into the agent after the user confirmed.
    Sent,
    /// Typed under a standing allowance, with no question asked.
    Auto,
    /// The user closed the question.
    Declined,
    /// Confirmed, but the daemon refused or the agent was gone.
    Failed,
    /// Refused before any question: empty, too long, unknown pane.
    Refused,
}

impl Outcome {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Sent => "sent",
            Self::Auto => "auto",
            Self::Declined => "declined",
            Self::Failed => "failed",
            Self::Refused => "refused",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Entry {
    pub(crate) at: DateTime<Utc>,
    #[serde(default)]
    pub(crate) from: Option<String>,
    pub(crate) to: String,
    pub(crate) text: String,
    pub(crate) outcome: Outcome,
    /// Why it failed or was refused.
    #[serde(default)]
    pub(crate) note: Option<String>,
}

impl Entry {
    pub(crate) fn new(
        from: Option<&str>,
        to: &str,
        text: &str,
        outcome: Outcome,
        note: Option<String>,
    ) -> Self {
        Self {
            at: Utc::now(),
            from: from.map(|from| safe_text(from, 64)),
            to: safe_text(to, 64),
            text: safe_text(text, TEXT_CHARS),
            outcome,
            note: note.map(|note| safe_text(&note, 200)),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Log {
    entries: Vec<Entry>,
}

impl Log {
    /// Oldest first.
    pub(crate) fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Adds `entry`; the oldest go once the log is full.
    pub(crate) fn push(&mut self, entry: Entry) {
        self.entries.push(entry);
        let extra = self.entries.len().saturating_sub(MAX_ENTRIES);
        self.entries.drain(..extra);
    }
}

fn path() -> Option<PathBuf> {
    crate::preferences::state_dir().map(|dir| dir.join("agent-messages.json"))
}

/// The saved log; empty when there is no file or it cannot be read.
/// Blocking.
pub(crate) fn load() -> Log {
    path()
        .and_then(|path| state_file::read(&path, FILE_LIMIT).ok().flatten())
        .and_then(|bytes| serde_json::from_slice(&bytes).ok())
        .unwrap_or_default()
}

/// Appends `entry` to the saved log. Blocking.
pub(crate) fn record(entry: Entry) -> crate::Result<()> {
    let path = path().ok_or(crate::Error::MissingStateRoot)?;
    let _turn = WRITE
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    let mut log = load();
    log.push(entry);
    state_file::write(&path, &log)
}

/// Appends `entry` off the UI thread; a failure is logged, never shown.
pub(crate) fn record_in_background(entry: Entry, cx: &gpui::App) {
    // Window tests must not write the developer's real state directory.
    if cfg!(test) {
        return;
    }
    cx.background_executor()
        .spawn(async move {
            if let Err(error) = record(entry) {
                tracing::warn!(%error, "Could not record an agent message");
            }
        })
        .detach();
}
