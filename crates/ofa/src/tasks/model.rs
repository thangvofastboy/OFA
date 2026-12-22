//! Roles and limits: which agent a sub-agent request starts, parsed at the
//! boundary, and the limits a new root offers before the user confirms.
use super::{Error, Result};
use crate::company::Effort;
use crate::config::Tasks;
use crate::ledger::Limits;
use crate::orchestrator::valid_model;
use crate::teleport::AgentKind;
use std::collections::BTreeMap;

/// The limits a root gets when `[tasks]` names none.
const MAX_RUNNING: u32 = 3;
const MAX_TOTAL: u32 = 12;
const MAX_DEPTH: u32 = 2;
/// The highest limits a new root may be given, wherever it is started:
/// the desktop dialog, the phone, or `[tasks]` defaults. The ledger keeps
/// at most 256 tasks per root (`ledger::tasks::MAX_TASKS_PER_ROOT`).
pub(crate) const LIMIT_MAX_TOTAL: u32 = 256;
/// The highest running or depth limit a new root may be given.
pub(crate) const LIMIT_MAX_STEP: u32 = 32;

/// The agent a request resolves to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Agent {
    pub(crate) effort: Option<Effort>,
    pub(crate) kind: AgentKind,
    pub(crate) model: Option<String>,
    pub(crate) role: Option<String>,
}

/// The agent for `role` in `roles`, with `kind`, `model` and `effort`
/// over it. A kind other than the role's drops the role's model, which
/// names a model of another AI.
pub(crate) fn resolve(
    roles: &BTreeMap<String, String>,
    role: Option<&str>,
    kind: Option<&str>,
    model: Option<&str>,
    effort: Option<&str>,
) -> Result<Agent> {
    let from_role = role
        .map(|role| {
            if !Tasks::valid_role(role) {
                return Err(Error::InvalidRole(role.to_owned()));
            }
            let agent = roles
                .get(role)
                .ok_or_else(|| Error::UnknownRole(role.to_owned()))?;
            Tasks::parse_agent(agent).ok_or_else(|| Error::Role {
                role: role.to_owned(),
                agent: agent.clone(),
            })
        })
        .transpose()?;
    let kind = kind
        .map(|kind| Tasks::parse_kind(kind).ok_or_else(|| Error::Kind(kind.to_owned())))
        .transpose()?;
    let (kind, role_model) = match (kind, from_role) {
        (Some(kind), Some((role_kind, model))) if kind == role_kind => (kind, model),
        (Some(kind), _) => (kind, None),
        (None, Some(found)) => found,
        (None, None) => return Err(Error::NoAgent),
    };
    let model = match model {
        Some(model) if valid_model(model) => Some(model.to_owned()),
        Some(model) => return Err(Error::InvalidModel(model.to_owned())),
        None => role_model,
    };
    let effort = effort
        .map(|effort| Effort::parse(effort).ok_or_else(|| Error::Effort(effort.to_owned())))
        .transpose()?;
    Ok(Agent {
        effort,
        kind,
        model,
        role: role.map(str::to_owned),
    })
}

/// The limits `config` offers a new root. Without its own list, the kinds
/// the role table names are allowed.
pub(crate) fn default_limits(config: &Tasks) -> Limits {
    let allowed_kinds = config.allowed_kinds.clone().unwrap_or_else(|| {
        let mut kinds: Vec<String> = config
            .roles()
            .values()
            .filter_map(|agent| Tasks::parse_agent(agent))
            .map(|(kind, _)| kind.name().to_owned())
            .collect();
        kinds.sort();
        kinds.dedup();
        kinds
    });
    Limits {
        // `[tasks]` has no upper bound; past one the forms would refuse it.
        max_running: config
            .max_running
            .unwrap_or(MAX_RUNNING)
            .min(LIMIT_MAX_STEP),
        max_total: config.max_total.unwrap_or(MAX_TOTAL).min(LIMIT_MAX_TOTAL),
        max_depth: config.max_depth.unwrap_or(MAX_DEPTH).min(LIMIT_MAX_STEP),
        allowed_kinds,
        allowed_profiles: Vec::new(),
        budget_micro_usd: None,
    }
}
