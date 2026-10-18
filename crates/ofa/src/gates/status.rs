//! Where each gate of a run stands, for its chip and `gate status`: from a
//! live loop when the window runs one, else from the run's timeline.
use super::GateKind;
use crate::{
    i18n::{tr, trf},
    ledger::{Entry, TimelineKind},
};
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum GateState {
    /// Not run yet.
    Pending,
    /// A step waits for the user's confirmation.
    Waiting,
    Running {
        round: u32,
        max: u32,
    },
    /// The agent works on a fix task.
    Fixing {
        round: u32,
        max: u32,
    },
    Passed {
        round: u32,
        flaky: u64,
    },
    Failed {
        round: u32,
        max: u32,
        findings: usize,
    },
    Error {
        reason: String,
    },
}

impl GateState {
    /// The chip's text, in the interface language.
    pub(crate) fn label(&self) -> String {
        match self {
            Self::Pending => tr("pending").to_owned(),
            Self::Waiting => tr("needs you").to_owned(),
            Self::Running { round, max } => trf("running {}/{}", &[round, max]),
            Self::Fixing { round, max } => trf("fixing {}/{}", &[round, max]),
            Self::Passed { .. } => tr("passed").to_owned(),
            Self::Failed { round, max, .. } => trf("failed {}/{}", &[round, max]),
            Self::Error { .. } => tr("error").to_owned(),
        }
    }

    /// The word `gate status` prints.
    pub(crate) fn key(&self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Waiting => "waiting",
            Self::Running { .. } => "running",
            Self::Fixing { .. } => "fixing",
            Self::Passed { .. } => "passed",
            Self::Failed { .. } => "failed",
            Self::Error { .. } => "error",
        }
    }
}

fn number(entry: &Entry, key: &str) -> Option<u64> {
    entry.payload.get(key).and_then(serde_json::Value::as_u64)
}

fn small(entry: &Entry, key: &str) -> u32 {
    number(entry, key)
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(1)
}

/// `kind`'s state after `entries`, oldest first: each gate entry moves it.
pub(crate) fn from_entries(entries: &[Entry], kind: GateKind) -> GateState {
    entries
        .iter()
        .filter(|entry| {
            entry
                .payload
                .get("gate")
                .and_then(serde_json::Value::as_str)
                == Some(kind.key())
        })
        .fold(GateState::Pending, |state, entry| {
            let round = small(entry, "round");
            let max = number(entry, "max_rounds")
                .and_then(|n| u32::try_from(n).ok())
                .unwrap_or(round);
            match entry.kind {
                TimelineKind::GateStarted => GateState::Running { round, max },
                TimelineKind::GatePassed => GateState::Passed {
                    round,
                    flaky: number(entry, "flaky").unwrap_or_default(),
                },
                TimelineKind::GateFailed => GateState::Failed {
                    round,
                    max,
                    findings: number(entry, "findings")
                        .and_then(|n| usize::try_from(n).ok())
                        .unwrap_or_default(),
                },
                TimelineKind::FixTaskCreated => GateState::Fixing { round, max },
                TimelineKind::GateError => GateState::Error {
                    reason: entry
                        .payload
                        .get("reason")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or_default()
                        .to_owned(),
                },
                _ => state,
            }
        })
}
