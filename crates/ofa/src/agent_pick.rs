//! Choosing how an agent is tuned to its work. A member's `[[agents]]` entry
//! can fix its AI, model, effort, skills, and claude-swap profile, or leave
//! any of them to be picked to fit the member's role and the task it was
//! given (`company::Tuning`). [`resolve`] is the pure rule: fixed values
//! always win, and only settings that are auto are picked, from what is
//! installed and known. [`gather`] reads that from disk, so it blocks.
//!
//! The picks are heuristics over words, not model calls: a light task (a
//! typo, docs, a rename) gets a small model at low effort, a heavy one
//! (architecture, security, a migration) the largest at high effort, and a
//! reviewer's work one step more thought. Skills are the installed ones whose
//! names or descriptions share words with the task and role. The profile is
//! the enabled one with the most quota left.
//!
//! - `skills`: reading installed skills.
//! - `rules`: classifying the work and matching skills.

mod rules;
mod skills;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

#[cfg(test)]
pub(crate) use rules::Level;
pub(crate) use rules::level;
pub(crate) use skills::{Skill, installed_skills};

use crate::{
    claude_swap::{self, Profile},
    company::{Effort, Member, Setting},
    teleport::AgentKind,
};
use std::path::Path;

/// The most skills picked for one task.
const MAX_PICKED_SKILLS: usize = 3;

/// What the agent is asked to do, and as whom.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Work {
    pub(crate) labels: Vec<String>,
    pub(crate) persona: Option<String>,
    /// Whether the member's role reviews, which asks for more thought.
    pub(crate) reviewer: bool,
    /// The member's role id.
    pub(crate) role: String,
    pub(crate) title: String,
}

/// What a dispatch carries for the worker that starts the agent to settle
/// its tuning: the member's settings and the work, and what it may pick.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tuned {
    /// The home directory profiles and skills are read from; `None` when
    /// unknown, which leaves only the installed AIs to pick from.
    pub(crate) home: Option<std::path::PathBuf>,
    /// The AIs installed on the repository's host.
    pub(crate) installed: Vec<AgentKind>,
    pub(crate) member: Member,
    pub(crate) work: Work,
}

/// What can be picked from.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Available {
    /// Profiles whose session already runs an agent, tried last.
    pub(crate) busy_profiles: Vec<String>,
    pub(crate) installed: Vec<AgentKind>,
    pub(crate) profiles: Vec<Profile>,
    pub(crate) skills: Vec<Skill>,
}

/// How the agent is tuned.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Picks {
    pub(crate) effort: Option<Effort>,
    pub(crate) kind: AgentKind,
    pub(crate) model: Option<String>,
    /// A claude-swap profile, for a Claude agent only.
    pub(crate) profile: Option<String>,
    pub(crate) skills: Vec<String>,
}

/// The tuning of `member` for `work`. `fallback` is the AI used when the
/// member fixes none and does not ask for an automatic pick.
pub(crate) fn resolve(
    member: &Member,
    fallback: AgentKind,
    work: &Work,
    available: &Available,
) -> Picks {
    let tuning = &member.tuning;
    let mode = tuning.mode;
    let kind = match member.kind {
        Some(kind) => kind,
        None if tuning.ai.is_auto(mode) => available
            .installed
            .iter()
            .copied()
            .min_by_key(|kind| AgentKind::ALL.iter().position(|other| other == kind))
            .unwrap_or(fallback),
        None => fallback,
    };
    // Claude Code's model aliases, effort, skills, and profiles apply to
    // Claude only; another AI keeps just what the member fixed.
    let claude = kind == AgentKind::Claude;
    let level = level(work);
    let model = match (&member.model, tuning.model.is_auto(mode) && claude) {
        (Some(model), _) => Some(model.clone()),
        (None, true) => Some(level.model().to_owned()),
        (None, false) => None,
    };
    let effort = match &tuning.effort {
        Setting::Fixed(effort) if claude => Some(*effort),
        setting if setting.is_auto(mode) && claude => {
            let effort = level.effort();
            Some(if work.reviewer {
                effort.raised()
            } else {
                effort
            })
        }
        _ => None,
    };
    let skills = match &tuning.skills {
        Setting::Fixed(names) if claude => names.clone(),
        setting if setting.is_auto(mode) && claude => {
            rules::match_skills(work, &available.skills, MAX_PICKED_SKILLS)
        }
        _ => Vec::new(),
    };
    let profile = match &tuning.profile {
        Setting::Fixed(name) if claude => Some(name.clone()),
        setting if setting.is_auto(mode) && claude => {
            let idle = claude_swap::least_used(&available.profiles, &available.busy_profiles);
            let any = claude_swap::least_used(&available.profiles, &[]);
            idle.or(any).map(|profile| profile.name.clone())
        }
        _ => None,
    };
    Picks {
        effort,
        kind,
        model,
        profile,
        skills,
    }
}

/// Reads what [`resolve`] picks from: the installed AIs are the caller's,
/// the profiles and skills come from `home`. Blocks.
pub(crate) fn gather(
    home: &Path,
    installed: Vec<AgentKind>,
    busy_profiles: Vec<String>,
) -> Available {
    Available {
        busy_profiles,
        installed,
        profiles: claude_swap::profiles(home),
        skills: installed_skills(home),
    }
}
