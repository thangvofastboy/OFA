//! A sub-agent requested by a running task's agent. The request is
//! authorized by task scope: it must come from the pane of a running task,
//! and the ledger places it against the root's limits in the same
//! transaction that inserts it, so the limits hold in this lowest sink
//! whatever the caller checked. A Claude profile outside the tree's list
//! waits for approval too; an unknown or disabled one is refused at once.
use super::profiles::{self, ProfilePick};
use super::{Caller, Env, Error, Result, launch, model, run_key};
use crate::ledger::{NewTask, ProfileChange, Reason, TaskState, TimelineKind, excerpt};
use chrono::Utc;
use serde::Serialize;

/// What the spawning agent asks for. Role, kind, model and effort are
/// parsed here, at the boundary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SpawnRequest {
    /// A task of the same root that must report done before this one starts.
    pub(crate) after: Option<i64>,
    pub(crate) effort: Option<String>,
    pub(crate) kind: Option<String>,
    pub(crate) model: Option<String>,
    /// A claude-swap profile for a Claude agent on this computer.
    pub(crate) profile: Option<String>,
    pub(crate) prompt: String,
    pub(crate) role: Option<String>,
}

/// Where a request landed, as the spawning agent reads it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Spawned {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) after: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) branch: Option<String>,
    pub(crate) id: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) pane: Option<String>,
    /// The profile its agent runs under once started, else the one asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) profile: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reason: Option<Reason>,
    pub(crate) state: TaskState,
    /// What the agent should know was ignored, as display text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) warning: Option<String>,
}

impl Spawned {
    /// Notes that its agent started in `launched`, as `now`, the task
    /// re-read, says: its state, and the profile it runs under.
    pub(super) fn started(&mut self, now: Option<crate::ledger::Task>, launched: launch::Launched) {
        self.state = now.as_ref().map_or(TaskState::Running, |task| task.state);
        if let Some(profile) = now.and_then(|task| task.launch_profile) {
            self.profile = Some(profile);
        }
        self.branch = Some(launched.branch);
        self.pane = Some(launched.pane);
    }
}

/// Records `request` as a child of `caller`'s task and, within the root's
/// limits, starts it from the caller's branch (or its `after` task's, once
/// that is done). Over a limit it waits for the user's approval; behind a
/// pending `after` task it is queued. Blocks.
pub(crate) fn spawn(env: &Env<'_>, caller: &Caller, request: &SpawnRequest) -> Result<Spawned> {
    let mut store = env.store()?;
    let parent = caller.task(&store)?;
    if parent.state != TaskState::Running {
        return Err(Error::CallerNotRunning {
            id: parent.id,
            state: parent.state,
        });
    }
    let agent = model::resolve(
        &env.config.roles(),
        request.role.as_deref(),
        request.kind.as_deref(),
        request.model.as_deref(),
        request.effort.as_deref(),
    )?;
    // The child runs on its parent's host.
    let applies = profiles::applies(agent.kind.name(), parent.host.as_deref());
    let warning = (request.profile.is_some() && !applies).then(|| profiles::IGNORED.to_owned());
    let allowed = store
        .limits(parent.root_id)?
        .map(|limits| limits.allowed_profiles)
        .unwrap_or_default();
    let profile = match profiles::choose(
        env,
        applies,
        &allowed,
        request.profile.clone().map(ProfilePick::Named),
    )? {
        ProfileChange::Set(profile) => profile,
        ProfileChange::Keep => None,
    };
    let new = NewTask {
        repo: parent.repo.clone(),
        title: super::prompt::title(&request.prompt),
        prompt: request.prompt.clone(),
        role: agent.role,
        kind: agent.kind.name().to_owned(),
        model: agent.model,
        effort: agent.effort.map(|effort| effort.key().to_owned()),
        profile,
        retry_of: None,
    };
    let placed = store.insert_child(parent.id, &new, request.after, Utc::now())?;
    let child = store
        .task(placed.id)?
        .ok_or(Error::NotFound { id: placed.id })?;
    super::note(
        &mut store,
        &child,
        parent.host.as_deref(),
        TimelineKind::TaskSpawned,
        &run_key(parent.id),
        serde_json::json!({
            "after": child.after_id,
            "kind": child.kind,
            "model": child.model,
            "parent": parent.id,
            "profile": child.profile,
            "prompt": excerpt(&child.prompt),
            "reason": placed.reason,
            "role": child.role,
            "state": placed.state,
        }),
    );
    let mut spawned = Spawned {
        after: request.after,
        branch: None,
        id: placed.id,
        pane: None,
        profile: child.profile.clone(),
        reason: placed.reason,
        state: placed.state,
        warning,
    };
    if placed.state == TaskState::Starting {
        let launched = launch::child(env, &mut store, placed.id)?;
        spawned.started(store.task(placed.id)?, launched);
    }
    Ok(spawned)
}
