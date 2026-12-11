//! The Claude session drawer: opening it, and reading the Claude Code session
//! of a pane. Reading shows names, sizes, token counts and clipped activity
//! labels only, never message text, environment values, headers or account
//! fields.
use crate::claude_session::{
    activity::{self, Activity},
    connectors::{Scope, Transport},
    context::Unusable,
};
use serde::{Deserialize, Serialize};

/// The most connectors a reply lists; the rest are counted.
pub(crate) const MAX_CONNECTORS: usize = 64;
/// The most notes a reply carries, each clipped by the sender.
pub(crate) const MAX_NOTES: usize = 8;
/// How long a read may take before the app gives up, in seconds.
pub(crate) const STATUS_WITHIN_SECONDS: u64 = 10;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum ClaudeOp {
    /// The plan, sub-agents, shells and changed files of `pane`'s session,
    /// or of the caller's own pane's.
    Activity {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pane: Option<String>,
    },
    /// Open the drawer. An open drawer is left as it is.
    Open,
    /// The session of `pane`, or of the caller's own pane.
    Status {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pane: Option<String>,
    },
}

impl ClaudeOp {
    #[cfg(any(unix, test))]
    pub(crate) fn wait_seconds(&self) -> u64 {
        match self {
            Self::Activity { .. } | Self::Status { .. } => STATUS_WITHIN_SECONDS,
            Self::Open => 0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Reply {
    Activity {
        activity: Box<ActivityReport>,
    },
    Opened {
        /// The drawer was open already, and was left alone.
        already_open: bool,
    },
    Status {
        status: Box<Status>,
    },
}

/// A context window, and whether it was inferred from usage (shown as "≥").
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct WindowSize {
    pub inferred: bool,
    pub tokens: u64,
}

/// The context split. `Split` rows are estimates from file sizes and the
/// session's first reply, never recorded; `Whole` is one total.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Breakdown {
    Split {
        /// Always true: no part of the split is recorded anywhere.
        estimated: bool,
        memory: u64,
        messages: u64,
        skills: u64,
        system_and_tools: u64,
    },
    Whole {
        reason: Unusable,
        total: u64,
    },
}

/// Whose config folder the session runs under.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Profile {
    /// `~/.claude` or `~/.config/claude`.
    Default,
    /// A folder `CLAUDE_CONFIG_DIR` named.
    Dir,
    /// A claude-swap profile.
    Swap { name: String },
    /// The projects folder is shared by several profiles, so the transcript
    /// cannot say which one the session runs under.
    Unknown,
}

/// A configured MCP server: name, scope and transport only.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ConnectorRow {
    pub name: String,
    pub scope: Scope,
    pub transport: Transport,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Status {
    pub breakdown: Breakdown,
    pub connectors: Vec<ConnectorRow>,
    /// Connectors beyond [`MAX_CONNECTORS`].
    pub connectors_omitted: usize,
    /// Where the session came from when it is not Herdr's own record.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub found_by: Option<FoundBy>,
    /// Estimated: the window less the autocompact buffer and the used tokens.
    pub free: Option<u64>,
    /// The autocompact buffer, an estimate.
    pub autocompact: Option<u64>,
    pub memory_files: usize,
    pub model: String,
    pub notes: Vec<String>,
    pub pane: String,
    pub profile: Profile,
    pub skills: usize,
    pub used: u64,
    pub window: Option<WindowSize>,
}

/// What a session does beside its conversation, with each list's counts.
/// The lists are capped where they are read, so the reply stays bounded.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ActivityReport {
    #[serde(flatten)]
    pub activity: Activity,
    pub counts: ActivityCounts,
    pub pane: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ActivityCounts {
    pub changed_files: usize,
    pub plan_done: usize,
    pub plan_steps: usize,
    pub shells: usize,
    pub shells_running: usize,
    pub sub_agents: usize,
    pub sub_agents_running: usize,
}

impl ActivityReport {
    pub(crate) fn new(pane: String, activity: Activity) -> Self {
        let counts = ActivityCounts {
            changed_files: activity.changed_files.len(),
            plan_done: activity.plan_done(),
            plan_steps: activity.plan.len(),
            shells: activity.shells.len(),
            shells_running: activity::running(&activity.shells),
            sub_agents: activity.sub_agents.len(),
            sub_agents_running: activity::running(&activity.sub_agents),
        };
        Self {
            activity,
            counts,
            pane,
        }
    }
}

/// How the session was found when Herdr did not name one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FoundBy {
    /// The newest transcript in the pane's folder.
    NewestInFolder,
}

#[cfg(test)]
mod tests;
