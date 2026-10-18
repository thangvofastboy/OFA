//! Tuning a dispatched agent to its work, on the worker thread that starts
//! it (reading skills and profiles and getting a profile's session ready
//! block). A request that carries a [`Tuned`] has its AI, model, effort,
//! skills, and claude-swap profile settled here from the member's settings
//! (`crate::agent_pick`); every fixed setting is used as written.
use super::{DispatchRequest, Result};
use crate::{
    agent_pick::{self, Available, Tuned},
    claude_swap,
    company::Effort,
    teleport::{AgentKind, Host},
};
use std::path::PathBuf;

/// What the agent is started with once its tuning is settled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Applied {
    /// The session directory the agent's Claude runs under, when a profile
    /// is used.
    pub(super) config_dir: Option<PathBuf>,
    pub(super) effort: Option<Effort>,
    pub(super) kind: AgentKind,
    pub(super) model: Option<String>,
    pub(super) profile: Option<String>,
    pub(super) skills: Vec<String>,
}

/// Settles `tuned` for `request`, which starts on `host`. A claude-swap
/// profile only applies on this machine, whose files hold the logins.
pub(super) fn apply(host: &Host, tuned: &Tuned, request: &DispatchRequest) -> Result<Applied> {
    let local_home = tuned.home.as_deref().filter(|_| host.is_local());
    let available = match tuned.home.as_deref() {
        Some(home) => agent_pick::gather(home, tuned.installed.clone(), claude_swap::busy()),
        None => Available {
            installed: tuned.installed.clone(),
            ..Available::default()
        },
    };
    let picks = agent_pick::resolve(&tuned.member, request.kind, &tuned.work, &available);
    let (profile, config_dir) = match (picks.profile, local_home) {
        (Some(profile), Some(home)) => {
            let swap_js = claude_swap::find_swap_js(
                home,
                std::env::var_os("CLAUDE_SWAP_JS")
                    .map(PathBuf::from)
                    .as_deref(),
            );
            let session = claude_swap::prepare(home, &profile, swap_js.as_deref())?;
            claude_swap::assigned(&profile);
            (Some(profile), Some(session.0))
        }
        _ => (None, None),
    };
    Ok(Applied {
        config_dir,
        effort: picks.effort,
        kind: picks.kind,
        model: picks.model,
        profile,
        skills: picks.skills,
    })
}

impl Applied {
    /// `request` with the settled tuning in place of what it had.
    pub(super) fn into_request(self, request: &DispatchRequest) -> DispatchRequest {
        let mut prompt = request.prompt.clone();
        if let Some(note) = skills_note(&self.skills) {
            prompt.push_str(&note);
        }
        DispatchRequest {
            config_dir: self.config_dir,
            effort: self.effort,
            kind: self.kind,
            model: self.model.filter(|model| super::valid_model(model)),
            prompt,
            tuning: None,
            ..request.clone()
        }
    }
}

/// The line that points the agent at its skills, or `None` without any.
pub(super) fn skills_note(skills: &[String]) -> Option<String> {
    if skills.is_empty() {
        return None;
    }
    let list: Vec<String> = skills.iter().map(|skill| format!("/{skill}")).collect();
    Some(format!(
        "\n\nSkills to use where they apply to this work: {}.",
        list.join(", ")
    ))
}
