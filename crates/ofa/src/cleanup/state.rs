//! What the Clean up drawer holds, as the command line reads it: no drawer, a
//! scan or removal under way, why there is no report, or the report. Built by
//! the window from its own state, so it never starts or changes anything.
use super::{ItemRef, Overview, Size, Step};
use serde::{Deserialize, Serialize};

/// Which part of a removal runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum RemovalStage {
    /// Caches, Docker leftovers, and prunable metadata.
    Items,
    /// Workspace worktrees, which the daemon removes one at a time.
    Worktrees,
}

/// Why a drawer shows no report.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FailureKind {
    /// Another scan was still running or stopping.
    Busy,
    NotLocal,
    RemovalBusy,
    RemovalStopped,
    ScanFailed,
    SpawnFailed,
    /// The scan's thread ended without a result.
    Stopped,
}

impl FailureKind {
    /// Why, in a few words, for the command line.
    pub(crate) fn why(self) -> &'static str {
        match self {
            Self::Busy => "another scan is still running or stopping",
            Self::NotLocal => "the window does not show this machine's own session",
            Self::RemovalBusy => "a scan or removal is still running or stopping",
            Self::RemovalStopped => "the removal stopped unexpectedly",
            Self::ScanFailed => "the scan failed",
            Self::SpawnFailed => "the scan could not start",
            Self::Stopped => "the scan stopped unexpectedly",
        }
    }
}

/// What the last removal did.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Removed {
    /// `freed` counts a lower bound or an unknown size. With `up_to` as
    /// well it is an estimate either way. Both flags are absent from an
    /// older app's reply, whose inexact `freed` is a lower bound, and left
    /// out while false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub at_least: bool,
    pub freed: Size,
    /// Worktrees the daemon was asked for and had not yet dropped.
    pub pending: usize,
    /// Items left alone because they changed since the scan.
    pub skipped: usize,
    /// `freed` counts an upper bound, such as a hard-linked home entry's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub up_to: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub(crate) enum State {
    /// No drawer is open in the window.
    Closed,
    Failed {
        /// The scan's own words, for the failures that have some.
        message: Option<String>,
        reason: FailureKind,
    },
    /// A scan finished; `last_removal` is what a removal before it did.
    Report {
        last_removal: Option<Removed>,
        report: Box<Overview>,
    },
    Removing {
        /// The program `current` runs now, as one line; an app before this
        /// field sends none.
        #[serde(default)]
        command: Option<String>,
        current: Option<ItemRef>,
        done: usize,
        stage: RemovalStage,
        total: usize,
    },
    /// `step` is `None` before the scan reports its first.
    Scanning { step: Option<Step> },
}

impl State {
    /// Nothing more will change without the user: a report or a failure.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(crate) fn settled(&self) -> bool {
        matches!(self, Self::Failed { .. } | Self::Report { .. })
    }
}
