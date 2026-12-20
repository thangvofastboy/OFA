// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-memory/src/model.rs.
// Changes: only `Kind`, stored in OFA's lessons file and parsed by `parse`.
//! What a lesson is, so a reader can tell a rule from a passing remark.

use serde::{Deserialize, Deserializer, Serialize};
use std::fmt;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    // keep-sorted start
    /// How to build, test, or run something here.
    Command,
    /// A choice that was made, and why.
    Decision,
    /// Something true about the code or its setup.
    #[default]
    Fact,
    /// A trap: what failed, and what works instead.
    Gotcha,
    /// Where work stands, for whoever picks it up next.
    Handoff,
    /// How the person wants things done.
    Preference,
    // keep-sorted end
}

impl Kind {
    /// Every kind, in the order help text names them.
    pub(crate) const ALL: &[Self] = &[
        Self::Fact,
        Self::Gotcha,
        Self::Command,
        Self::Decision,
        Self::Preference,
        Self::Handoff,
    ];

    /// [`Self::ALL`]'s names, for an error that lists them.
    pub(crate) const LISTED: &str = "fact, gotcha, command, decision, preference, handoff";

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Command => "command",
            Self::Decision => "decision",
            Self::Fact => "fact",
            Self::Gotcha => "gotcha",
            Self::Handoff => "handoff",
            Self::Preference => "preference",
        }
    }

    /// The kind's English label for the window, a key for `tr`; `as_str`
    /// stays the CLI and file word.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Command => crate::i18n::trk("Command"),
            Self::Decision => crate::i18n::trk("Decision"),
            Self::Fact => crate::i18n::trk("Fact"),
            Self::Gotcha => crate::i18n::trk("Gotcha"),
            Self::Handoff => crate::i18n::trk("Handoff"),
            Self::Preference => crate::i18n::trk("Preference"),
        }
    }

    /// The kind `text` names, as `ofa lessons add --kind` takes it.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|kind| kind.as_str() == text)
    }
}

/// A kind a newer OFA added, or a value that is not a word, reads as a
/// fact, so one unknown or damaged kind does not make the whole file
/// unreadable; the next write stores it as `fact`.
impl<'de> Deserialize<'de> for Kind {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(serde_json::Value::deserialize(deserializer)?
            .as_str()
            .and_then(Self::parse)
            .unwrap_or_default())
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.pad(self.as_str())
    }
}
