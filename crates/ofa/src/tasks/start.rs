//! A new root task: the supervisor agent the user starts for a goal. The
//! user's confirmation of the start dialog (or the phone's form) is the one
//! approval for every sub-agent that stays inside the limits it showed.
use super::launch::{self, Origin};
use super::profiles::{self, ProfilePick};
use super::{Env, Error, Result, prompt};
use crate::company::{Company, Effort};
use crate::ledger::{Limits, NewTask, ProfileChange, TimelineKind, actor};
use crate::orchestrator::{place, valid_model};
use crate::policy::{self, Actor, Intent};
use crate::teleport::AgentKind;
use chrono::Utc;
use herdr_client::ConnectTarget;
use serde::Serialize;
use std::sync::Arc;

/// What the user confirmed.
#[derive(Clone, Debug)]
pub(crate) struct StartRequest {
    /// The active company, whose repository rules, dispatch level and
    /// budgets apply; `Company::default()` when none is configured. Every
    /// task of the tree gets its push guard.
    pub(crate) company: Arc<Company>,
    pub(crate) effort: Option<Effort>,
    pub(crate) goal: String,
    pub(crate) kind: AgentKind,
    pub(crate) limits: Limits,
    pub(crate) model: Option<String>,
    /// The supervisor's claude-swap profile; `None` and `Auto` pick the
    /// least used one the tree allows. A name may be outside the tree's
    /// list: the user picked both in the same dialog.
    pub(crate) profile: Option<ProfilePick>,
    /// The repository's Git common directory, as Herdr's snapshot names it.
    pub(crate) repo_key: String,
    /// The repository's remote URL, which a company's repository rule may
    /// name instead of its path.
    pub(crate) repo_remote: Option<String>,
    /// The company's spend in its budget period, when known.
    pub(crate) spend: Option<f64>,
    /// The Herdr session the supervisor starts in.
    pub(crate) target: ConnectTarget,
    /// A Herdr workspace of the repository; its parent gets the worktree.
    pub(crate) workspace_id: String,
}

/// The new root and where its supervisor runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Started {
    pub(crate) branch: String,
    pub(crate) id: i64,
    pub(crate) pane: String,
    /// What the user should know the policy let through, such as a company
    /// past its hard budget, as display text.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) warning: Option<String>,
}

/// Records the root task and starts its supervisor from the repository's
/// `HEAD`, as the user confirmed `request`. Blocks.
pub(crate) fn start(env: &Env<'_>, request: &StartRequest) -> Result<Started> {
    // Only a local or SSH session can be scripted with `herdr`, as the
    // orchestrator tab requires.
    if matches!(
        request.target,
        ConnectTarget::Socket(_) | ConnectTarget::Wsl { .. }
    ) {
        return Err(Error::UnsupportedTarget);
    }
    // As `[tasks]` config requires: a zero limit would leave a root that
    // can never start a sub-agent.
    let limits = &request.limits;
    for (limit, value) in [
        ("max_running", limits.max_running),
        ("max_total", limits.max_total),
        ("max_depth", limits.max_depth),
    ] {
        if value == 0 {
            return Err(Error::ZeroLimit { limit });
        }
    }
    if let Some(model) = request.model.as_deref().filter(|model| !valid_model(model)) {
        return Err(Error::InvalidModel(model.to_owned()));
    }
    let main_root = policy::main_checkout(&request.repo_key);
    // As the orchestrator view's `policy_context` builds it; a new root has
    // no run spend yet.
    let context = policy::Context {
        company: Arc::clone(&request.company),
        home: env.policy_home.map(ToOwned::to_owned),
        repo_path: Some(main_root.clone()),
        repo_remote: request.repo_remote.clone(),
        spend: request.spend,
        ..policy::Context::default()
    };
    let grant = policy::authorize(&context, &Actor::User, Intent::Dispatch)?;
    let ssh = place(&request.target).0;
    let applies = profiles::applies(request.kind.name(), ssh.as_deref());
    let profile = match profiles::choose(
        env,
        applies,
        &request.limits.allowed_profiles,
        request.profile.clone(),
    )? {
        ProfileChange::Set(profile) => profile,
        ProfileChange::Keep => None,
    };
    let ignored = matches!(request.profile, Some(ProfilePick::Named(_))) && !applies;
    let host = env.host(&request.target)?;
    let mut store = env.store()?;
    let new = NewTask {
        repo: request.repo_key.clone(),
        title: prompt::title(&request.goal),
        prompt: request.goal.clone(),
        role: None,
        kind: request.kind.name().to_owned(),
        model: request.model.clone(),
        effort: request.effort.map(|effort| effort.key().to_owned()),
        profile,
        retry_of: None,
    };
    let id = store.insert_root(
        &new,
        &request.limits,
        Some(&request.company.slug),
        Utc::now(),
    )?;
    let root = store.task(id)?.ok_or(Error::NotFound { id })?;
    super::note(
        &mut store,
        &root,
        ssh.as_deref(),
        TimelineKind::TaskSpawned,
        actor::USER,
        serde_json::json!({
            "kind": root.kind,
            "model": root.model,
            "profile": root.profile,
            "title": root.title,
        }),
    );
    let guidance = prompt::guidance(&host, &main_root.to_string_lossy(), env.cancelled);
    let roles = env.config.roles();
    let text = prompt::supervisor(&guidance, &root, &request.limits, &roles);
    let origin = Origin {
        base: "HEAD",
        company: Some(&request.company.slug),
        host: &host,
        prompt: &text,
        target: &request.target,
        workspace: &request.workspace_id,
    };
    let launched = launch::failing(&mut store, id, |store| {
        launch::worktree(env, store, &root, &origin)
    })?;
    Ok(Started {
        branch: launched.branch,
        id,
        pane: launched.pane,
        warning: grant
            .warning()
            .map(ToString::to_string)
            .or_else(|| ignored.then(|| profiles::IGNORED.to_owned())),
    })
}
