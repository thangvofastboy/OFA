//! How far a company's autopilot goes: off; supervised, where it plans and
//! proposes and the user approves every action; and auto, where it also
//! carries out the proposals whose permission level is `auto`.
use crate::i18n::trk;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AutopilotMode {
    #[default]
    Off,
    /// Plans and queues proposals; nothing runs until the user approves it.
    Supervised,
    /// Plans, then carries out on its own each proposal whose every action
    /// the company's matrix sets to `auto`; the rest wait for the user.
    Auto,
}

impl AutopilotMode {
    pub(crate) const ALL: [Self; 3] = [Self::Off, Self::Supervised, Self::Auto];

    /// The name the ledger stores, a storage contract.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Supervised => "supervised",
            Self::Auto => "auto",
        }
    }

    /// The stored name read back; an unknown one is off, so a newer build's
    /// mode never turns into proposing here.
    pub(crate) fn parse(stored: &str) -> Self {
        Self::ALL
            .into_iter()
            .find(|mode| mode.key() == stored)
            .unwrap_or_default()
    }

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Off => trk("Off"),
            Self::Supervised => trk("Supervised"),
            Self::Auto => trk("Auto"),
        }
    }

    /// Whether it carries out `auto`-level proposals without approval.
    pub(crate) fn acts(self) -> bool {
        self == Self::Auto
    }

    /// Whether it plans and proposes.
    pub(crate) fn proposes(self) -> bool {
        self != Self::Off
    }
}
