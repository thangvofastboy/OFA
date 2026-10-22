//! What the supervised autopilot needs from the orchestrator without a view:
//! the dispatch an approved proposal starts, composed as the dispatch dialog
//! composes it with its defaults (the built-in prompt, the item's context and
//! the repository's goal, the member's persona), so the prompt module stays
//! private here.
use super::{DispatchRequest, Item, Snapshot, naming, prompt};
use crate::{
    agent_pick::{Tuned, Work},
    company::{Company, RepoRef, Tuning},
    teleport::AgentKind,
};
use std::path::Path;

/// Who works on a proposed dispatch, and where its worktree goes.
#[derive(Clone, Debug)]
pub(crate) struct Assignment<'a> {
    pub(crate) company: &'a Company,
    pub(crate) member: Option<&'a str>,
    pub(crate) persona: Option<&'static str>,
    pub(crate) kind: AgentKind,
    pub(crate) model: Option<String>,
    /// The Herdr workspace whose repository gets the new worktree.
    pub(crate) workspace_id: String,
    pub(crate) home: Option<&'a Path>,
}

/// The dispatch of `item`, listed in `snapshot`, as `assignment` says.
pub(crate) fn dispatch_request(
    snapshot: &Snapshot,
    item: &Item,
    assignment: Assignment<'_>,
) -> DispatchRequest {
    let repo = snapshot.repo.as_ref();
    let remote = repo
        .and_then(|info| info.remote.as_ref())
        .map(|remote| remote.url.as_str());
    let goal = assignment.company.goal_for(
        &RepoRef {
            path: repo.map(|info| Path::new(info.main_root.as_str())),
            remote,
        },
        assignment.home,
    );
    let mut context = prompt::Context::resolve(item, &snapshot.items);
    context.repo_goal = goal;
    context.lessons = repo
        .map(|info| crate::lessons::load(info.repository.id()).to_send())
        .unwrap_or_default();
    context.earlier_attempts = prompt::earlier_attempts(item, &snapshot.runs);
    let persona = assignment.persona.and_then(crate::personas::find);
    let framing = prompt::Framing {
        persona,
        context: Some(&context),
    };
    let tuning = tuning(snapshot, item, &assignment);
    DispatchRequest {
        item_key: item.key.canonical(),
        config_dir: None,
        effort: None,
        kind: assignment.kind,
        model: assignment.model.filter(|model| super::valid_model(model)),
        prompt: prompt::compose_framed(item, None, "", framing),
        record: (item.key.source.provider == super::Provider::Linear)
            .then(|| Box::new(item.clone())),
        branch: naming::branch(item),
        workspace_id: assignment.workspace_id,
        base: None,
        elsewhere: None,
        member: assignment.member.map(str::to_owned),
        persona: assignment.persona.map(str::to_owned),
        routine: None,
        tuning,
    }
}

/// What the worker needs to settle the member's tuning, when the member has
/// any setting beyond a plain AI and model: a mode, an effort, skills, a
/// profile, or an automatic AI or model.
fn tuning(snapshot: &Snapshot, item: &Item, assignment: &Assignment<'_>) -> Option<Box<Tuned>> {
    let member = assignment.company.member(assignment.member?)?;
    let tuning = &member.tuning;
    let plain = *tuning == Tuning::default();
    if plain {
        return None;
    }
    let reviewer = assignment
        .company
        .roles
        .iter()
        .find(|role| role.id == member.role)
        .is_some_and(|role| role.permissions.review && !role.permissions.dispatch);
    Some(Box::new(Tuned {
        home: crate::config::home().ok(),
        installed: snapshot.installed.as_deref().cloned().unwrap_or_default(),
        member: member.clone(),
        work: Work {
            labels: item.labels.clone(),
            persona: assignment.persona.map(str::to_owned),
            reviewer,
            role: member.role.clone(),
            title: item.title.clone(),
        },
    }))
}
