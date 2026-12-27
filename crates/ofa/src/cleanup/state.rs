//! What the Clean up drawer holds, as the command line reads it: no drawer, a
//! scan or removal under way, why there is no report, or the report. Built by
//! the window from its own state, so it never starts or changes anything.
use super::{FreedGroup, ItemRef, Overview, Size, Step};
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
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    /// What each group freed, what stayed, and the disks' space; absent
    /// from an older app's reply.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report: Option<RunSummary>,
    /// Items left alone because they changed since the scan.
    pub skipped: usize,
    /// `freed` counts an upper bound, such as a hard-linked home entry's.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub up_to: bool,
}

/// The most items a run summary names as not removed or unconfirmed,
/// together; the rest are counted.
pub(crate) const MAX_STAYED: usize = 20;

/// What a finished removal did, group by group, as the phone and
/// `cleanup status` read it. Bounded: names and reasons are clipped, and
/// at most [`MAX_STAYED`] stayed items are listed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct RunSummary {
    pub freed: Vec<GroupFreed>,
    /// Stayed items past [`MAX_STAYED`].
    #[serde(default)]
    pub more_skipped: usize,
    /// Items not removed, with why, including worktrees Herdr still has to remove.
    pub skipped: Vec<Stayed>,
    /// Each disk's free space before the scan and after the run; empty
    /// until both reads are in.
    pub space: Vec<SpaceChange>,
    /// Items an SSH device may already have removed: neither removed nor
    /// left. Listed before `skipped` within [`MAX_STAYED`]; absent from an
    /// older app's reply.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unconfirmed: Vec<Stayed>,
    /// Unconfirmed items past [`MAX_STAYED`].
    #[serde(default, skip_serializing_if = "is_zero")]
    pub more_unconfirmed: usize,
}

fn is_zero(count: &usize) -> bool {
    *count == 0
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct GroupFreed {
    pub group: FreedGroup,
    pub size: Size,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Stayed {
    pub name: String,
    pub reason: String,
}

/// One disk's free bytes around a run.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct SpaceChange {
    pub after: u64,
    pub before: u64,
    pub mount: String,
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
        last_removal: Option<Box<Removed>>,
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
    /// A clean up a phone or an automatic run asked for waits `starts_in`
    /// seconds, during which it can be cancelled at the computer or from
    /// the phone.
    Starting {
        /// The phone's name, or [`THIS_COMPUTER`] when the computer asked.
        device: String,
        /// Who asked; an app before this field only counted down for phones.
        #[serde(default)]
        requested_by: StartedBy,
        starts_in: u64,
    },
}

/// The `device` of a clean up this computer asked for itself, untranslated
/// like a phone's name.
pub(crate) const THIS_COMPUTER: &str = "this computer";

/// Who asked for a clean up that waits to start.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StartedBy {
    // keep-sorted start
    Auto,
    Desktop,
    #[default]
    Phone,
    // keep-sorted end
}

impl State {
    /// Nothing more will change without the user: a report or a failure.
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket asks
    pub(crate) fn settled(&self) -> bool {
        matches!(self, Self::Failed { .. } | Self::Report { .. })
    }
}
