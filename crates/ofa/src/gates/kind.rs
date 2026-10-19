//! The gates: the repository's own checks, end-to-end tests, and a code review.
use crate::{company::Gates, i18n::trk, policy::Intent};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GateKind {
    Checks,
    E2e,
    Review,
}

impl GateKind {
    /// Every gate, in the order a run takes them.
    pub(crate) const ALL: [Self; 3] = [Self::Checks, Self::E2e, Self::Review];

    /// The word timeline payloads and the command line use.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Checks => "checks",
            Self::E2e => "e2e",
            Self::Review => "review",
        }
    }

    pub(crate) fn parse(word: &str) -> Option<Self> {
        match word {
            "checks" => Some(Self::Checks),
            "e2e" => Some(Self::E2e),
            "review" | "code_review" => Some(Self::Review),
            _ => None,
        }
    }

    /// The English label; show it with `tr`.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Checks => trk("Checks"),
            Self::E2e => trk("E2E tests"),
            Self::Review => trk("Code review"),
        }
    }

    /// What the policy is asked before the gate runs.
    pub(crate) fn intent(self) -> Intent {
        match self {
            Self::Checks => Intent::RunChecks,
            Self::E2e => Intent::RunE2e,
            Self::Review => Intent::RunCodeReview,
        }
    }

    /// Whether `gates` turns this gate on.
    pub(crate) fn enabled(self, gates: &Gates) -> bool {
        match self {
            Self::Checks => gates.checks,
            Self::E2e => gates.e2e,
            Self::Review => gates.code_review,
        }
    }

    /// The tool the gate runs, as errors name it.
    pub(crate) fn tool(self) -> &'static str {
        match self {
            Self::Checks => "checks",
            Self::E2e => "e2e",
            Self::Review => "ocr",
        }
    }
}
