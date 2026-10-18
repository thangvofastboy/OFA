//! How an agent is tuned to its work: which AI, model, effort, skills, and
//! Claude profile it runs with. Each is chosen by hand (`Fixed`), left to the
//! agent's own default (`Unset`), or picked for the role and the task by
//! `crate::agent_pick` (`Auto`). A member in `mode = "auto"` treats every
//! setting it leaves unset as `Auto`; a `manual` one (the default) uses only
//! what is written.
use super::{Problem, fields::Fields};
use crate::teleport::AgentKind;

/// The word that asks for an automatic pick.
pub(crate) const AUTO: &str = "auto";
/// The most skills one member names.
pub(crate) const MAX_SKILLS: usize = 16;

/// One setting of a member.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Setting<T> {
    /// Nothing said: the agent's default, or `Auto` in an auto-mode member.
    #[default]
    Unset,
    Auto,
    Fixed(T),
}

impl<T> Setting<T> {
    /// Whether this setting is picked for the task, given the member's mode.
    pub(crate) fn is_auto(&self, mode: Mode) -> bool {
        match self {
            Self::Auto => true,
            Self::Unset => mode == Mode::Auto,
            Self::Fixed(_) => false,
        }
    }
}

/// Whether a member's unset settings are picked for it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Every setting is as written; unset ones keep the agent's default.
    #[default]
    Manual,
    /// Settings left unset are picked to fit the role and the task.
    Auto,
}

impl Mode {
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Auto => AUTO,
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "manual" => Some(Self::Manual),
            AUTO => Some(Self::Auto),
            _ => None,
        }
    }
}

/// How hard the agent thinks, as Claude Code's `--effort` takes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Effort {
    Low,
    Medium,
    High,
    Xhigh,
    Max,
}

impl Effort {
    pub(crate) const ALL: [Self; 5] = [Self::Low, Self::Medium, Self::High, Self::Xhigh, Self::Max];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
            Self::Xhigh => "xhigh",
            Self::Max => "max",
        }
    }

    pub(crate) fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|effort| effort.key() == text)
    }

    /// One step up, as a reviewer's work is given more thought.
    pub(crate) fn raised(self) -> Self {
        Self::ALL
            .into_iter()
            .find(|effort| *effort > self)
            .unwrap_or(self)
    }
}

/// A member's tuning settings, as the file writes them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tuning {
    /// The AI, when it is `Auto`; a fixed one is the member's `kind`.
    pub(crate) ai: Setting<AgentKind>,
    pub(crate) effort: Setting<Effort>,
    /// When the member's model is `Auto`; a fixed one is its `model`.
    pub(crate) model: Setting<String>,
    pub(crate) mode: Mode,
    /// A claude-swap profile, whose Claude login the agent runs under.
    pub(crate) profile: Setting<String>,
    pub(crate) skills: Setting<Vec<String>>,
}

/// Whether `name` could name a skill or a profile: it ends up in a prompt
/// and a path, so no separators, spaces, or leading dots.
pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && !name.starts_with(['-', '.'])
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Reads the tuning keys of one `[[agents]]` table, leaving `kind` and
/// `model` to the caller, which sees whether they said `auto`.
pub(super) fn parse(
    fields: &mut Fields<'_>,
    member: &str,
    kind: Setting<AgentKind>,
    model: Setting<String>,
) -> Result<Tuning, Problem> {
    let mode = match fields.text("mode")? {
        None => Mode::Manual,
        Some(text) => Mode::parse(&text).ok_or_else(|| Problem::UnknownValue {
            field: fields.field("mode"),
            value: text,
            expected: "manual or auto",
        })?,
    };
    let effort = match fields.text("effort")? {
        None => Setting::Unset,
        Some(text) if text == AUTO => Setting::Auto,
        Some(text) => {
            Setting::Fixed(Effort::parse(&text).ok_or_else(|| Problem::UnknownValue {
                field: fields.field("effort"),
                value: text,
                expected: "auto, low, medium, high, xhigh, or max",
            })?)
        }
    };
    let profile = match fields.text("profile")? {
        None => Setting::Unset,
        Some(text) if text == AUTO => Setting::Auto,
        Some(text) if valid_name(&text) => Setting::Fixed(text),
        Some(profile) => {
            return Err(Problem::InvalidName {
                member: member.to_owned(),
                field: "profile",
                value: profile,
            });
        }
    };
    let skills = parse_skills(fields, member)?;
    Ok(Tuning {
        ai: kind,
        effort,
        model,
        mode,
        profile,
        skills,
    })
}

fn parse_skills(fields: &mut Fields<'_>, member: &str) -> Result<Setting<Vec<String>>, Problem> {
    // `skills = "auto"` is a string; a list is the fixed form.
    if let Some(text) = fields.text_or_strings("skills", MAX_SKILLS)? {
        return match text {
            Either::Text(text) if text == AUTO => Ok(Setting::Auto),
            Either::Text(other) => Err(Problem::UnknownValue {
                field: fields.field("skills"),
                value: other,
                expected: "auto or a list of skill names",
            }),
            Either::List(list) => {
                if let Some(bad) = list.iter().find(|name| !valid_name(name)) {
                    return Err(Problem::InvalidName {
                        member: member.to_owned(),
                        field: "skills",
                        value: bad.clone(),
                    });
                }
                Ok(Setting::Fixed(list))
            }
        };
    }
    Ok(Setting::Unset)
}

/// A key that holds either a word or a list of words.
pub(super) enum Either {
    Text(String),
    List(Vec<String>),
}
