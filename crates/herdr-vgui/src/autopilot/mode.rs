//! How far a company's autopilot goes. Only two modes exist: off, and
//! supervised, where it plans and proposes but the user approves every
//! action. A fully automatic mode is not implemented.
use crate::i18n::trk;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AutopilotMode {
    #[default]
    Off,
    /// Plans and queues proposals; nothing runs until the user approves it.
    Supervised,
}

impl AutopilotMode {
    pub(crate) const ALL: [Self; 2] = [Self::Off, Self::Supervised];

    /// The name the ledger stores, a storage contract.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Supervised => "supervised",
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
        }
    }

    /// Whether it plans and proposes.
    pub(crate) fn proposes(self) -> bool {
        self != Self::Off
    }
}
