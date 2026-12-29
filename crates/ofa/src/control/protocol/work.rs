//! Worktree notes, and the work flows that end in a dialog of the app's own:
//! restoring a checkpoint, running a worktree script, teleporting, and
//! fanning a prompt out. A command opens the flow already pointed at the
//! caller's checkout; the user still confirms it in the app.
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum WorkOp {
    /// Every worktree note, most recently edited first.
    Notes,
    /// The note on the caller's checkout.
    Note,
    /// Replace the caller's checkout's note; empty text clears it.
    SetNote { text: String },
    /// Open the checkpoints of the caller's checkout, with `id` chosen to
    /// restore once the user confirms.
    Restore {
        #[serde(default)]
        id: Option<String>,
    },
    /// Run one of the caller's repository's worktree scripts in a new tab.
    /// An untrusted script still asks the user first.
    Script { kind: Script },
    /// Open the teleport dialog for the caller's worktree, reviewing `host`.
    Teleport { host: String },
    /// Open the fan-out dialog with this prompt and these agents.
    FanOut(FanOutRequest),
    /// Open a routine's filled-in dispatch dialog: of the company named, else
    /// the active one. The user confirms it there.
    Routine {
        name: String,
        #[serde(default)]
        company: Option<String>,
    },
    /// Start one quality gate on a run of a repository the window's
    /// orchestrator shows, as its Run gates button does; a step the
    /// company's matrix sets to `confirm` waits for the user there.
    Gate {
        run: String,
        gate: crate::gates::GateKind,
    },
    /// Emergency stop: turn every company's autopilot off at once and clear
    /// its waiting proposals. Nothing it proposed runs afterwards.
    AutopilotStop,
    /// Link the agent in the caller's pane to a Discord channel, so allowed
    /// users' messages there are typed into it and its status changes are
    /// posted back.
    DiscordLink { channel: String },
    /// End the link of the caller's tab.
    DiscordUnlink,
    /// Open the remote-control window, where a phone is paired and removed.
    /// The pairing code appears only there, never in the answer.
    RemoteOpen,
    /// Open the saved database connection `id` in a new tab of the caller's
    /// window. Only the id travels: the app reads the connection from its
    /// own file, so a caller cannot point a saved password at another host.
    DbOpen { id: String },
    /// Ask the user in the app whether to type `text` into the agent in pane
    /// `to`, as a message from the caller's pane. Nothing is typed before
    /// they confirm.
    Message { to: String, text: String },
    /// End every standing allowance to message without asking.
    MessageRevoke,
    /// Stage all changes and create a local commit on the caller's checkout.
    Commit { message: String },
    /// Open the dispatch dialog again for the issue of run `run`, in the
    /// orchestrator that lists it, with `note` as its extra instructions.
    /// The user confirms the dialog there.
    Retry { run: String, note: String },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Script {
    Setup,
    Run,
    Archive,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FanOutRequest {
    pub prompt: String,
    /// Agent kinds by name (`claude`, `codex`, ...), each with how many.
    pub agents: Vec<(String, u8)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct NoteInfo {
    pub host: String,
    pub repository: String,
    pub branch: String,
    pub text: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Reply {
    /// The most recent notes that fit one answer; `omitted` older ones did not.
    Notes {
        notes: Vec<NoteInfo>,
        #[serde(default)]
        omitted: usize,
    },
    Note {
        note: Option<NoteInfo>,
    },
}

#[cfg(test)]
mod tests;
