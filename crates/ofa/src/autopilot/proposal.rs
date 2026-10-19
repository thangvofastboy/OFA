//! What the supervised autopilot proposes: one step, why, and what it is
//! about. A proposal is data in the approval queue; only the user's approval
//! carries it out, as the user.
use crate::{company::Action, i18n::trk, ledger::excerpt};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// The action a proposal asks the user to approve.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum Step {
    /// Start `member`'s agent on `item`, by canonical key, in the
    /// repository whose main checkout is `repo`.
    Dispatch {
        repo: String,
        item: String,
        member: String,
        #[serde(default)]
        persona: Option<String>,
    },
    /// Run the repository's quality gates on run `run`.
    RunGates { repo: String, run: String },
    /// Start `member`'s agent to review the work of run `run`, on its
    /// `branch`, for `item`.
    Handoff {
        repo: String,
        run: String,
        item: String,
        branch: String,
        member: String,
    },
    /// Mark run `run`'s work ready for review.
    MarkReady { repo: String, run: String },
    /// Merge pull request `number`, whose head is the run's `branch`, by
    /// `method` (`merge`, `squash`, or `rebase`).
    Merge {
        repo: String,
        run: String,
        branch: String,
        number: u64,
        method: String,
    },
    /// Open the due routine's filled-in dispatch dialog.
    Routine { routine: String, due: DateTime<Utc> },
}

/// One proposal: its step, the reason it reads with, and the item it is
/// about, as the queue shows them.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Proposal {
    pub(crate) step: Step,
    pub(crate) reason: String,
    /// The issue or pull request, as `#12 Title`.
    #[serde(default)]
    pub(crate) issue: Option<String>,
}

impl Proposal {
    pub(crate) fn new(step: Step, reason: String, issue: Option<String>) -> Self {
        Self {
            step,
            reason: excerpt(&reason),
            issue: issue.map(|issue| excerpt(&issue)),
        }
    }

    /// Equal for proposals of the same thing, whatever their reason or
    /// member, so the queue holds one of each.
    pub(crate) fn key(&self) -> String {
        match &self.step {
            Step::Dispatch { repo, item, .. } => format!("dispatch|{repo}|{item}"),
            Step::RunGates { repo, run } => format!("gates|{repo}|{run}"),
            Step::Handoff {
                repo, run, member, ..
            } => format!("handoff|{repo}|{run}|{member}"),
            Step::MarkReady { repo, run } => format!("ready|{repo}|{run}"),
            Step::Merge { repo, run, .. } => format!("merge|{repo}|{run}"),
            Step::Routine { routine, due } => format!("routine|{routine}|{}", due.timestamp()),
        }
    }

    /// What kind of step it is, as the queue labels it.
    pub(crate) fn label(&self) -> &'static str {
        match self.step {
            Step::Dispatch { .. } => trk("Dispatch"),
            Step::RunGates { .. } => trk("Run gates"),
            Step::Handoff { .. } => trk("Hand off to review"),
            Step::MarkReady { .. } => trk("Mark ready for review"),
            Step::Merge { .. } => trk("Merge"),
            Step::Routine { .. } => trk("Routine dispatch"),
        }
    }

    /// The repository it acts in.
    pub(crate) fn repo(&self) -> Option<&str> {
        match &self.step {
            Step::Dispatch { repo, .. }
            | Step::Handoff { repo, .. }
            | Step::RunGates { repo, .. }
            | Step::MarkReady { repo, .. }
            | Step::Merge { repo, .. } => Some(repo),
            Step::Routine { .. } => None,
        }
    }

    pub(crate) fn member(&self) -> Option<&str> {
        match &self.step {
            Step::Dispatch { member, .. } | Step::Handoff { member, .. } => Some(member),
            _ => None,
        }
    }

    pub(crate) fn persona(&self) -> Option<&str> {
        match &self.step {
            Step::Dispatch { persona, .. } => persona.as_deref(),
            _ => None,
        }
    }

    /// The matrix actions the step takes, all of which must be `auto` for
    /// the autopilot to carry it out unasked. `None` for a step that always
    /// needs the user: a routine only opens a dialog to confirm in.
    pub(crate) fn actions(&self) -> Option<&'static [Action]> {
        match self.step {
            Step::Dispatch { .. } | Step::Handoff { .. } => Some(&[Action::Dispatch]),
            Step::RunGates { .. } => {
                Some(&[Action::RunChecks, Action::RunE2e, Action::RunCodeReview])
            }
            Step::MarkReady { .. } => Some(&[]),
            Step::Merge { .. } => Some(&[Action::Merge]),
            Step::Routine { .. } => None,
        }
    }

    /// Whether it starts new agent work, which the hard budget pauses.
    pub(crate) fn dispatches(&self) -> bool {
        matches!(
            self.step,
            Step::Dispatch { .. } | Step::Handoff { .. } | Step::Routine { .. }
        )
    }
}
