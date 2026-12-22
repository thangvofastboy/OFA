//! Why a task operation was refused or failed. Refusals name the task and
//! what to do, since an agent reads them as the command's answer.

pub(crate) type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("Task {id} was already re-run as task {by}")]
    AlreadyRetried { id: i64, by: i64 },
    #[error("Task {id} is {state}; only a running task can do this")]
    CallerNotRunning {
        id: i64,
        state: crate::ledger::TaskState,
    },
    #[error(transparent)]
    ClaudeSwap(#[from] crate::claude_swap::Error),
    /// The conversation of task `id`'s agent is not in the new profile's
    /// session, so a restart there could not resume it.
    #[error(
        "Task {id}'s conversation is not shared with the new Claude profile; its agent keeps \
         running"
    )]
    ConversationNotShared { id: i64 },
    /// Task `id` waits on task `after`, which ended without succeeding.
    #[error("Re-run task {after} first")]
    DependencyNotDone { id: i64, after: i64 },
    /// The orchestrator opened another dialog before the cancel confirm
    /// could show; nothing was asked.
    #[error("A dialog is open in the orchestrator; close it first")]
    DialogOpen,
    #[error(
        "Task {id} has uncommitted changes in its worktree; commit them first, or report with \
         --allow-dirty"
    )]
    DirtyWorktree { id: i64 },
    #[error("Unknown effort {0:?}; use low, medium, high, xhigh or max")]
    Effort(String),
    #[error(transparent)]
    Git(Box<crate::Error>),
    #[error("Not a model name: {0:?}")]
    InvalidModel(String),
    #[error("Not a role name: {0:?}; a role is at most 32 lowercase letters, digits, - or _")]
    InvalidRole(String),
    #[error("Unknown agent kind {0:?}")]
    Kind(String),
    #[error("Task {id} could not start its agent")]
    LaunchFailed {
        id: i64,
        /// Whether this launch moved the task from `starting` to `failed`;
        /// false when something else, as the watcher, ended it first.
        marked: bool,
        #[source]
        source: Box<Error>,
    },
    #[error("Could not start a thread for the launch")]
    LaunchThread(#[source] std::io::Error),
    #[error(transparent)]
    Ledger(#[from] crate::ledger::Error),
    #[error("The limits of task {id} changed meanwhile; reopen them")]
    LimitsChanged { id: i64 },
    #[error("The message is empty")]
    MessageEmpty,
    #[error("The message is longer than {max} characters")]
    MessageTooLong { max: usize },
    #[error("Name a role or an agent kind for the sub-agent")]
    NoAgent,
    #[error(
        "No Claude profile that root task {root} allows can be used; enable one in claude-swap \
         or widen the tree's list"
    )]
    NoAllowedProfile { root: i64 },
    #[error("No other enabled Claude profile can run task {id}")]
    NoOtherProfile { id: i64 },
    #[error("Task {id} is not a Claude agent; only Claude agents have a profile")]
    NotClaude { id: i64 },
    #[error("No task {id}")]
    NotFound { id: i64 },
    #[error("Task {id} has no launched agent to start from")]
    NotLaunched { id: i64 },
    #[error("Task {id} is not open")]
    NotOpen { id: i64 },
    #[error("Task {id}'s pane no longer runs its agent")]
    NotOwnAgent { id: i64 },
    #[error("Task {id} is {state}; only a failed or cancelled task can be re-run")]
    NotRetriable {
        id: i64,
        state: crate::ledger::TaskState,
    },
    #[error("Task {id} is a sub-task; only a root task's tree has these controls")]
    NotRoot { id: i64 },
    #[error("Pane {pane} runs no open task; ofa task commands work only from a task's own pane")]
    NotTaskPane { pane: String },
    #[error("Task {id} is not waiting for approval")]
    NotWaiting { id: i64 },
    #[error("Task {id} runs on another computer; only agents on this computer have a profile")]
    OnHost { id: i64 },
    #[error(
        "Task {id} still has open sub-tasks {children:?}; wait for them, or report with \
         --cancel-children"
    )]
    OpenChildren { id: i64, children: Vec<i64> },
    #[error(transparent)]
    Orchestrator(#[from] crate::orchestrator::Error),
    #[error("The supervisor of task {id} has ended; start a new task")]
    ParentEnded { id: i64 },
    #[error(transparent)]
    Policy(#[from] crate::policy::Denied),
    #[error("Claude profile {name:?} is disabled in claude-swap")]
    ProfileDisabled { name: String },
    #[error("Claude profile {name:?} cannot be used: claude-swap no longer lists it enabled")]
    ProfileUnavailable { name: String },
    #[error("The report is {size} bytes; at most {limit} are kept")]
    ReportTooLarge { size: usize, limit: usize },
    #[error("Role {role:?} maps to {agent:?}, which is not kind or kind:model")]
    Role { role: String, agent: String },
    #[error("Task {id} is a root task; start it again as a new task")]
    RootRetry { id: i64 },
    #[error("Task {id} already runs under Claude profile {name:?}")]
    SameProfile { id: i64, name: String },
    #[error("{operation} failed")]
    Script {
        operation: &'static str,
        #[source]
        source: herdr_client::Error,
    },
    #[error("Task {id}'s agent did not stop; it keeps running under its old profile")]
    StopFailed { id: i64 },
    #[error("Task {id} was cancelled while its agent started")]
    Superseded { id: i64 },
    #[error("Task {id}'s agent could not start under the new profile{}", restored_note(*.restored))]
    SwitchFailed {
        id: i64,
        /// Whether the agent runs again under its old profile.
        restored: bool,
        #[source]
        source: Box<Error>,
    },
    #[error("Task {id}'s Claude profile is being changed; try again when it is done")]
    SwitchInProgress { id: i64 },
    #[error("claude-swap has no profile {name:?}; {}", allows(.allowed))]
    UnknownProfile { name: String, allowed: Vec<String> },
    #[error("Unknown role {0:?}")]
    UnknownRole(String),
    #[error("This host cannot run task agents")]
    UnsupportedHost,
    #[error("Tasks need a local or SSH Herdr session")]
    UnsupportedTarget,
    #[error("The {limit} limit must be at least 1")]
    ZeroLimit { limit: &'static str },
    // keep-sorted end
}

/// The profiles a tree allows, as a refusal names them.
fn allows(allowed: &[String]) -> String {
    if allowed.is_empty() {
        return "this tree allows any enabled profile".to_owned();
    }
    format!("this tree allows: {}", allowed.join(", "))
}

/// What a failed profile switch left running, as its refusal says it.
fn restored_note(restored: bool) -> &'static str {
    if restored {
        "; it runs again under its old profile"
    } else {
        "; its pane is left at the shell"
    }
}
