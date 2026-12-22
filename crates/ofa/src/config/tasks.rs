//! `[tasks]`: the agent dispatch hub's role table and the limits a new
//! root task starts with. The user confirms the limits for each root task;
//! these are only what the start dialog offers first.
//!
//! Like other sections, a value that cannot be right refuses the file: a
//! limit of 0, an unknown agent kind, or a role that cannot name a branch.
//! Agent kinds are kept as Herdr names them, whatever case the file uses.
use crate::{orchestrator::valid_model, teleport::AgentKind};
use serde::{Deserialize, Deserializer, de::Error as _};
use std::collections::BTreeMap;

/// The built-in role table: role, then `kind` or `kind:model`.
pub(crate) const DEFAULT_ROLES: &[(&str, &str)] = &[
    // keep-sorted start
    ("code", "claude:sonnet"),
    ("design", "codex"),
    ("plan", "claude:opus"),
    ("review", "claude:opus"),
    // keep-sorted end
];

/// The longest role name; it becomes part of a branch name.
const MAX_ROLE_LEN: usize = 32;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Tasks {
    /// Agent kinds a sub-agent may start as without approval; `None` allows
    /// the kinds the role table names.
    #[serde(deserialize_with = "kinds")]
    pub allowed_kinds: Option<Vec<String>>,
    /// How deep sub-agents may nest under the supervisor; 2 when unset.
    #[serde(deserialize_with = "at_least_one")]
    pub max_depth: Option<u32>,
    /// Sub-agents of one root running at once; 3 when unset.
    #[serde(deserialize_with = "at_least_one")]
    pub max_running: Option<u32>,
    /// Sub-agents of one root, at any depth; 12 when unset.
    #[serde(deserialize_with = "at_least_one")]
    pub max_total: Option<u32>,
    /// `[tasks.roles]`: role = "kind" or "kind:model", each over the
    /// built-in role of that name, so naming one keeps the others.
    #[serde(deserialize_with = "roles")]
    pub roles: BTreeMap<String, String>,
}

impl Tasks {
    /// The role table: the built-in roles with the user's over them.
    pub(crate) fn roles(&self) -> BTreeMap<String, String> {
        let mut roles: BTreeMap<String, String> = DEFAULT_ROLES
            .iter()
            .map(|(role, agent)| ((*role).to_owned(), (*agent).to_owned()))
            .collect();
        roles.extend(self.roles.clone());
        roles
    }

    /// An agent kind, whatever its case.
    pub(crate) fn parse_kind(kind: &str) -> Option<AgentKind> {
        AgentKind::parse(&kind.to_ascii_lowercase())
    }

    /// `kind` or `kind:model` as the role table writes an agent.
    pub(crate) fn parse_agent(agent: &str) -> Option<(AgentKind, Option<String>)> {
        let (kind, model) = match agent.split_once(':') {
            Some((kind, model)) => (kind, Some(model)),
            None => (agent, None),
        };
        let kind = Self::parse_kind(kind)?;
        match model {
            Some(model) if !valid_model(model) => None,
            model => Some((kind, model.map(str::to_owned))),
        }
    }

    /// Whether `role` can name a branch: at most 32 lowercase letters,
    /// digits, `-` and `_`.
    pub(crate) fn valid_role(role: &str) -> bool {
        !role.is_empty()
            && role.len() <= MAX_ROLE_LEN
            && role.bytes().all(|byte| {
                byte.is_ascii_lowercase() || byte.is_ascii_digit() || matches!(byte, b'-' | b'_')
            })
    }
}

fn at_least_one<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u32>, D::Error> {
    match u32::deserialize(deserializer)? {
        0 => Err(D::Error::custom("a [tasks] limit must be at least 1")),
        limit => Ok(Some(limit)),
    }
}

fn kinds<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<Vec<String>>, D::Error> {
    Vec::<String>::deserialize(deserializer)?
        .iter()
        .map(|kind| {
            Tasks::parse_kind(kind)
                .map(|kind| kind.name().to_owned())
                .ok_or_else(|| D::Error::custom(format!("unknown agent kind {kind:?}")))
        })
        .collect::<Result<_, _>>()
        .map(Some)
}

fn roles<'de, D: Deserializer<'de>>(deserializer: D) -> Result<BTreeMap<String, String>, D::Error> {
    BTreeMap::<String, String>::deserialize(deserializer)?
        .into_iter()
        .map(|(role, agent)| {
            if !Tasks::valid_role(&role) {
                return Err(D::Error::custom(format!(
                    "role {role:?} is not at most 32 lowercase letters, digits, - or _"
                )));
            }
            let (kind, model) = Tasks::parse_agent(&agent).ok_or_else(|| {
                D::Error::custom(format!(
                    "role {role:?} maps to {agent:?}, which is not kind or kind:model"
                ))
            })?;
            let agent = match model {
                Some(model) => format!("{}:{model}", kind.name()),
                None => kind.name().to_owned(),
            };
            Ok((role, agent))
        })
        .collect()
}
