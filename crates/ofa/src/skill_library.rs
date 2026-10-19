//! A library of bundled agent skills, grouped by category, that the user
//! turns on or off one by one or a category at a time. A skill that is on is
//! written to `~/.claude/skills` and `~/.agents/skills` like `agent_skill`'s;
//! one that is off is removed. Only files this app wrote, recognized by their
//! marker, are ever replaced or removed, and nothing is on until chosen, as
//! every installed skill costs agents context.

mod catalog;
mod packs;
mod selection;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

pub(crate) use catalog::ENTRIES;
pub(crate) use packs::{PACKS, Pack};
pub(crate) use selection::{Selection, Share, apply};

use crate::i18n::trk;
use std::path::PathBuf;

/// Why the library could not be read or applied.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("No agent folder under the home directory to install skills into")]
    NoAgentFolder,
    #[error("There is no skill category {0:?}")]
    NoCategory(String),
    #[error("There is no skill pack {0:?}")]
    NoPack(String),
    #[error("There is no bundled skill {0:?}")]
    NoSkill(String),
    #[error("Could not install the agent skill at {}: {source}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    // keep-sorted end
}

pub type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Category {
    Quality,
    Testing,
    Planning,
    Security,
    Context,
    Onboarding,
    Critique,
    Agents,
    Languages,
    Frontend,
    Mobile,
    Data,
    DevOps,
    Design,
    Marketing,
    Business,
    Finance,
    Healthcare,
}

impl Category {
    /// The order the Skills tab lists them in.
    pub(crate) const ALL: [Self; 18] = [
        Self::Quality,
        Self::Testing,
        Self::Planning,
        Self::Security,
        Self::Context,
        Self::Onboarding,
        Self::Critique,
        Self::Agents,
        Self::Languages,
        Self::Frontend,
        Self::Mobile,
        Self::Data,
        Self::DevOps,
        Self::Design,
        Self::Marketing,
        Self::Business,
        Self::Finance,
        Self::Healthcare,
    ];

    pub(crate) fn id(self) -> &'static str {
        match self {
            Self::Quality => "quality",
            Self::Testing => "testing",
            Self::Planning => "planning",
            Self::Security => "security",
            Self::Context => "context",
            Self::Onboarding => "onboarding",
            Self::Critique => "critique",
            Self::Agents => "agents",
            Self::Languages => "languages",
            Self::Frontend => "frontend",
            Self::Mobile => "mobile",
            Self::Data => "data",
            Self::DevOps => "devops",
            Self::Design => "design",
            Self::Marketing => "marketing",
            Self::Business => "business",
            Self::Finance => "finance",
            Self::Healthcare => "healthcare",
        }
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Quality => trk("Code quality"),
            Self::Testing => trk("Testing"),
            Self::Planning => trk("Planning"),
            Self::Security => trk("Security"),
            Self::Context => trk("Context and tokens"),
            Self::Onboarding => trk("Onboarding"),
            Self::Critique => trk("Critique"),
            Self::Agents => trk("Agent orchestration"),
            Self::Languages => trk("Languages and backend"),
            Self::Frontend => trk("Frontend"),
            Self::Mobile => trk("Mobile"),
            Self::Data => trk("Data and research"),
            Self::DevOps => trk("DevOps and infrastructure"),
            Self::Design => trk("Design and media"),
            Self::Marketing => trk("Marketing and SEO"),
            Self::Business => trk("Business and operations"),
            Self::Finance => trk("Finance and web3"),
            Self::Healthcare => trk("Healthcare"),
        }
    }

    pub(crate) fn parse(id: &str) -> Result<Self> {
        Self::ALL
            .into_iter()
            .find(|category| category.id() == id)
            .ok_or_else(|| Error::NoCategory(id.to_owned()))
    }
}
