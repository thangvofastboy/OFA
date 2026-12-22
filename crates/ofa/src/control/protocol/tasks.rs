//! The agent dispatch hub's task commands. `start` and `cancel` only open
//! the app's own dialogs, which the user confirms; `open` only shows the
//! Tasks tab. `spawn`, `report` and `wait` act for the task whose agent runs
//! in the caller's pane, and are refused from any other pane. Listing and showing read OFA's ledger in the
//! calling process and send nothing.
use crate::ledger::{Reason, ReportStatus, TaskState};
use serde::{Deserialize, Deserializer, Serialize, de::Error as _};
use std::str::FromStr;

/// How long `spawn` may take: its sub-agent's launch (a worktree, the
/// agent, its prompt) runs before the answer, as the watcher's launch
/// deadline allows one.
#[cfg(any(unix, test))]
pub(crate) const SPAWN_SECONDS: u64 = 300;
/// How long `report` may take: it may stop the agents of the sub-tasks it
/// cancels, each `herdr` call bounded on its own.
#[cfg(any(unix, test))]
pub(crate) const REPORT_SECONDS: u64 = 120;
/// How much longer than its own wait `wait` is given, so the answer its
/// poll gives as the wait ends arrives before the request expires.
#[cfg(any(unix, test))]
pub(crate) const WAIT_GRACE_SECONDS: u64 = 5;

/// How long `wait` polls for its sub-tasks when asked to wait
/// `wait_seconds`: within the longest a request may wait, less the grace.
#[cfg(any(unix, test))]
pub(crate) fn polled_seconds(wait_seconds: u64) -> u64 {
    wait_seconds.min(super::MAX_WAIT_SECONDS - WAIT_GRACE_SECONDS)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum TaskOp {
    /// Open the app's dialog asking to cancel task `id`.
    Cancel { id: i64 },
    /// Open or focus the Tasks tab of the caller's workspace, showing task
    /// `id` when given. Changes nothing, so it asks nothing.
    Open {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<i64>,
    },
    /// The caller's task reports its outcome.
    Report {
        #[serde(default)]
        allow_dirty: bool,
        #[serde(default)]
        cancel_children: bool,
        #[serde(deserialize_with = "parsed")]
        status: ReportStatus,
        text: String,
    },
    /// The caller's task asks for a sub-agent.
    Spawn {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        after: Option<i64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        effort: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kind: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        model: Option<String>,
        /// A claude-swap profile name for a Claude sub-agent on this
        /// computer; the app checks it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        profile: Option<String>,
        prompt: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        role: Option<String>,
    },
    /// Open the app's new-task dialog with this goal, supervisor and limits.
    Start(StartDraft),
    /// The caller's sub-tasks that ended and whose notice is still owed:
    /// task `id` only, or any. Waits up to `wait_seconds` for one.
    Wait {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        id: Option<i64>,
        #[serde(default)]
        wait_seconds: u64,
    },
}

impl TaskOp {
    #[cfg(any(unix, test))]
    pub(crate) fn wait_seconds(&self) -> u64 {
        match self {
            Self::Report { .. } => REPORT_SECONDS,
            Self::Spawn { .. } => SPAWN_SECONDS,
            Self::Wait { wait_seconds, .. } => polled_seconds(*wait_seconds) + WAIT_GRACE_SECONDS,
            // The dialog opens once the window shows the caller's workspace.
            Self::Start(_) => super::tabs::ARRIVE_WAIT_SECONDS,
            Self::Cancel { .. } | Self::Open { .. } => 0,
        }
    }
}

/// What `start` asks the dialog to show. Kind, model and effort are names
/// the app parses; absent, the supervisor is the role table's `plan`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct StartDraft {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effort: Option<String>,
    pub goal: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default)]
    pub limits: LimitsDraft,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The supervisor's claude-swap profile: a name, or `auto` for the
    /// least used one the tree allows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    /// The repository's Git common directory, as the caller resolved it;
    /// absent, the caller's own workspace's repository.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
}

/// Limits over the `[tasks]` defaults; absent ones keep the default.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct LimitsDraft {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_kinds: Option<Vec<String>>,
    /// Claude profiles sub-agents may use without approval; an empty list
    /// allows any enabled one, the inverse of `allowed_kinds`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_profiles: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub budget_micro_usd: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_depth: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_running: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_total: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Reply {
    /// The app asks the user in its own dialog; nothing happens until they
    /// confirm.
    Asked,
    /// What `wait` took: the sub-tasks that ended, whose notice it delivered
    /// instead of the watcher. Empty when none ended in time.
    Ended(Ended),
    Reported(Reported),
    Spawned(Box<Spawned>),
}

/// Where a spawn request landed, as the spawning agent reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Spawned {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    pub id: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pane: Option<String>,
    /// The claude-swap profile its agent runs under once started, else the
    /// one asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(
        default,
        deserialize_with = "parsed_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub reason: Option<Reason>,
    #[serde(deserialize_with = "parsed")]
    pub state: TaskState,
    /// What the spawning agent should know was ignored, such as a profile
    /// asked for a Codex agent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub warning: Option<String>,
}

/// The sub-tasks `wait` took, oldest first. No report text: the parent reads
/// each with `ofa task show`, where it is marked as data.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Ended {
    pub tasks: Vec<EndedTask>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct EndedTask {
    pub id: i64,
    #[serde(
        default,
        deserialize_with = "parsed_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub reason: Option<Reason>,
    #[serde(
        default,
        deserialize_with = "parsed_option",
        skip_serializing_if = "Option::is_none"
    )]
    pub report_status: Option<ReportStatus>,
    #[serde(deserialize_with = "parsed")]
    pub state: TaskState,
}

impl From<&crate::ledger::Task> for EndedTask {
    fn from(task: &crate::ledger::Task) -> Self {
        Self {
            id: task.id,
            reason: task.reason,
            report_status: task.report_status,
            state: task.state,
        }
    }
}

/// What a report did.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Reported {
    /// Open sub-tasks cancelled with the report.
    #[serde(default)]
    pub cancelled: Vec<i64>,
    pub id: i64,
    #[serde(deserialize_with = "parsed")]
    pub state: TaskState,
}

impl From<crate::tasks::Spawned> for Spawned {
    fn from(spawned: crate::tasks::Spawned) -> Self {
        Self {
            after: spawned.after,
            branch: spawned.branch,
            id: spawned.id,
            pane: spawned.pane,
            profile: spawned.profile,
            reason: spawned.reason,
            state: spawned.state,
            warning: spawned.warning,
        }
    }
}

impl From<crate::tasks::Reported> for Reported {
    fn from(reported: crate::tasks::Reported) -> Self {
        Self {
            cancelled: reported.cancelled,
            id: reported.id,
            state: reported.state,
        }
    }
}

/// A ledger name read back through its own parser, so the wire accepts
/// exactly the names the ledger stores.
fn parsed<'de, D: Deserializer<'de>, T: FromStr>(deserializer: D) -> Result<T, D::Error> {
    let name = String::deserialize(deserializer)?;
    name.parse()
        .map_err(|_| D::Error::custom(format!("unknown name {name:?}")))
}

fn parsed_option<'de, D: Deserializer<'de>, T: FromStr>(
    deserializer: D,
) -> Result<Option<T>, D::Error> {
    Option::<String>::deserialize(deserializer)?
        .map(|name| {
            name.parse()
                .map_err(|_| D::Error::custom(format!("unknown name {name:?}")))
        })
        .transpose()
}

#[cfg(test)]
mod tests;
