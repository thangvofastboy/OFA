//! The orchestrator: a repository's issues and pull requests, and the agent
//! runs dispatched for them.
//!
//! Its records live in the per-repository SQLite database agent-launcher also
//! uses, so both applications can run at the same time against one
//! repository, the way herdr and OFA share a daemon. agent-launcher's
//! `docs/shared-state.md` is the contract this module implements: the file's
//! location, its schema version, key formats, and which application may write
//! which rows. OFA writes only the runs it owns, and never takes
//! agent-launcher's `runtime.lock`.

mod actions;
mod error;
mod github;
mod headless;
pub(crate) mod linear;
mod location;
mod model;
mod naming;
mod prompt;
mod repo;
mod seen;
mod service;
mod store;
mod tab;
mod view;
mod window;

pub(crate) use actions::worktree_agent::{
    AgentStart, Launch, PROMPT_STARTS, launch, model_flags, start_agent,
};
pub(crate) use actions::{
    Action, DispatchRequest, agent_name, base_commit, host_snapshot, parent_workspace, place,
    target_at, valid_model,
};
pub(crate) use error::{Error, Result};
pub(crate) use headless::{Assignment, dispatch_request};
pub(crate) use location::{Repository, database_path};
pub(crate) use model::Backend;
#[cfg(test)]
pub(crate) use model::Workspace;
pub(crate) use model::{
    Activity, Checkpoint, HerdrSession, Item, ItemKey, LinearMeta, Owner, Provider, PullRequest,
    Run, RunState, SourceKey,
};
pub(crate) use naming::{LiveBranch, review_branch};
pub(crate) use prompt::{compose_handoff, fence_from, nonce};
#[cfg(all(test, unix))]
pub(crate) use service::SourceStatus;
pub(crate) use service::{
    DRAFT_ITEM, LinearAsk, LinearReply, Notice, Request, Service, Snapshot, SyncState, Timing,
};
pub(crate) use store::{Access, SCHEMA_VERSION, Store};
pub(crate) use tab::{LiveCache, Orchestrator};
pub(crate) use tab::{MAX_POPUP_WIDTH, OrchestratorPopup};
pub(crate) use view::{
    Event, GateRefusal, LiveAgent, Look, MAX_NOTE, OrchestratorView, RetryRefusal,
    TaskStartPrefill, task_state_label,
};
pub(crate) use window::Detached;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
