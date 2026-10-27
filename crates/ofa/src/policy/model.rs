//! Who acts, what they want to do, what the policy knows when it decides,
//! and the grant it hands back.
use crate::{
    company::{Action, Company},
    ledger::{ReviewEvent, ReviewState, Subject, actor},
};
use std::{
    fmt,
    path::{Path, PathBuf},
    sync::Arc,
};

/// A member's id in the active company's organization chart.
pub(crate) type MemberId = String;

/// Who asks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Actor {
    /// The person using OFA, through the app's own controls, whose
    /// dialogs are already the confirmation `confirm` asks for.
    User,
    /// An agent acting as a member, as one of its commands identifies it.
    Member(MemberId),
    /// The autopilot, on a member's behalf.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "the autopilot acts from phase 7")
    )]
    Autopilot(MemberId),
}

impl Actor {
    /// The name the timeline records.
    pub(crate) fn name(&self) -> String {
        match self {
            Self::User => actor::USER.to_owned(),
            Self::Member(id) => format!("member:{id}"),
            Self::Autopilot(id) => format!("autopilot:{id}"),
        }
    }

    /// The member acting, if any.
    pub(crate) fn member(&self) -> Option<&str> {
        match self {
            Self::User => None,
            Self::Member(id) | Self::Autopilot(id) => Some(id),
        }
    }
}

/// A reviewer's verdict on a run.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Verdict {
    /// The run's work is ready for a reviewer.
    Ready,
    Approve,
    /// Changes are needed before it can be approved.
    Changes,
}

impl Verdict {
    pub(crate) const ALL: [Self; 3] = [Self::Ready, Self::Approve, Self::Changes];

    /// The word the command line takes.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Approve => "approve",
            Self::Changes => "changes",
        }
    }

    pub(crate) fn parse(word: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|verdict| verdict.key() == word)
    }

    /// The `verdict` a timeline entry's payload names, which
    /// [`ReviewEvent::of`] reads back.
    pub(crate) fn stored(self) -> &'static str {
        match self {
            Self::Ready => "review",
            Self::Approve => "approve",
            Self::Changes => "changes",
        }
    }

    pub(crate) fn event(self) -> ReviewEvent {
        match self {
            Self::Ready => ReviewEvent::RequestReview,
            Self::Approve => ReviewEvent::Approve,
            Self::Changes => ReviewEvent::RequestChanges,
        }
    }
}

/// What the actor wants to do. Most map onto an [`Action`] of the
/// permission matrix; a comment and a review verdict have no level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Intent {
    // keep-sorted start
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "no action closes an issue since beads were removed"
        )
    )]
    CloseIssue,
    Comment,
    CreateFixTask,
    DeleteWorktree,
    Dispatch,
    /// Forgetting a run in OFA. Like `Comment` it has no matrix row: only
    /// the user clicking for it asks.
    ForgetRun,
    /// A change the user makes to an issue on Linear. Like `Comment` it has no
    /// matrix row: only the user clicking for it asks.
    LinearWrite,
    Merge,
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "agent pull requests arrive in a later phase")
    )]
    OpenPr,
    PushBranch,
    Review(Verdict),
    RunChecks,
    RunCodeReview,
    RunE2e,
    SendPrompt,
    Stop,
    // keep-sorted end
}

impl Intent {
    /// The matrix row whose level applies.
    pub(crate) fn action(self) -> Option<Action> {
        Some(match self {
            Self::CloseIssue => Action::CloseIssue,
            Self::CreateFixTask => Action::CreateFixTask,
            Self::DeleteWorktree => Action::DeleteWorktree,
            Self::Dispatch => Action::Dispatch,
            Self::Merge => Action::Merge,
            Self::OpenPr => Action::OpenPr,
            Self::PushBranch => Action::PushBranch,
            Self::RunChecks => Action::RunChecks,
            Self::RunCodeReview => Action::RunCodeReview,
            Self::RunE2e => Action::RunE2e,
            Self::SendPrompt => Action::SendPrompt,
            Self::Stop => Action::StopAgent,
            Self::Comment | Self::ForgetRun | Self::LinearWrite | Self::Review(_) => return None,
        })
    }

    /// Whether it costs model tokens, so budgets apply.
    pub(crate) fn spends(self) -> bool {
        matches!(
            self,
            Self::CreateFixTask
                | Self::Dispatch
                | Self::RunCodeReview
                | Self::RunE2e
                | Self::SendPrompt
        )
    }

    /// The name the timeline records.
    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Comment => "comment",
            Self::ForgetRun => "forget_run",
            Self::LinearWrite => "linear_write",
            Self::Review(verdict) => verdict.key(),
            intent => intent.action().map_or("", Action::key),
        }
    }
}

/// What the policy knows when it decides: the company and the facts about
/// the repository, run, and spend that its checks read. Fields a check
/// does not need may stay at their defaults.
#[derive(Clone, Debug, Default)]
pub(crate) struct Context {
    /// The branch merged into or pushed to, for protected branches.
    pub(crate) branch: Option<String>,
    pub(crate) company: Arc<Company>,
    /// The home directory `~` in a repository rule stands for.
    pub(crate) home: Option<PathBuf>,
    /// Runs the company's agents have going now.
    pub(crate) live_runs: usize,
    /// What the acting member, or the one `on_behalf_of` names, spent in
    /// the budget period, when known.
    pub(crate) member_spend: Option<f64>,
    /// The member whose role's spend cap applies when the actor is the user
    /// or the autopilot acting for them, as in a dispatch for a member.
    pub(crate) on_behalf_of: Option<String>,
    /// Whether an agent acts on the run it is itself working in.
    pub(crate) own_run: bool,
    /// The repository's main checkout.
    pub(crate) repo_path: Option<PathBuf>,
    /// The repository's remote URL.
    pub(crate) repo_remote: Option<String>,
    /// The run's review state, for the review gate; `None` when unknown.
    pub(crate) review: Option<ReviewState>,
    /// What the run acted on has spent in all, when known.
    pub(crate) run_spend: Option<f64>,
    /// The company's spend in its budget period, when known.
    pub(crate) spend: Option<f64>,
    /// Whose timeline a denial is recorded in.
    pub(crate) subject: Option<Subject>,
}

/// The main checkout of the repository whose Git common directory is
/// `common`, as repository rules name it: the parent of a `.git`
/// directory, else the directory itself (a bare repository).
pub(crate) fn main_checkout(common: &str) -> PathBuf {
    let path = Path::new(common);
    match path.file_name() {
        Some(name) if name == ".git" => path.parent().unwrap_or(path).to_owned(),
        _ => path.to_owned(),
    }
}

/// Something the user may do but should know about.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Warning {
    HardBudget {
        spend: f64,
        hard: f64,
    },
    RunBudget {
        spend: f64,
        cap: f64,
    },
    SpendCap {
        member: String,
        spend: f64,
        cap: f64,
    },
    /// Within a fifth of the role's cap, which has not been reached yet.
    SpendCapNear {
        member: String,
        spend: f64,
        cap: f64,
    },
}

impl fmt::Display for Warning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::HardBudget { spend, hard } => write!(
                f,
                "The company spent ${spend:.2}, at or past its hard budget of ${hard:.2}"
            ),
            Self::RunBudget { spend, cap } => write!(
                f,
                "This run spent ${spend:.2}, at or past its limit of ${cap:.2}"
            ),
            Self::SpendCap { member, spend, cap } => write!(
                f,
                "Member {member} spent ${spend:.2}, at or past its role's cap of ${cap:.2}"
            ),
            Self::SpendCapNear { member, spend, cap } => write!(
                f,
                "Member {member} spent ${spend:.2} of its role's cap of ${cap:.2}"
            ),
        }
    }
}

/// Permission to carry out one intent. Its fields are private and it has no
/// public constructor, so only [`super::authorize`] makes one; the actions
/// it unlocks take it by value or reference and check what it covers.
#[derive(Debug, PartialEq)]
pub(crate) struct Grant {
    actor: Actor,
    company: String,
    intent: Intent,
    warning: Option<Warning>,
}

impl Grant {
    pub(super) fn new(
        actor: Actor,
        company: String,
        intent: Intent,
        warning: Option<Warning>,
    ) -> Self {
        Self {
            actor,
            company,
            intent,
            warning,
        }
    }

    pub(crate) fn actor(&self) -> &Actor {
        &self.actor
    }

    /// The slug of the company it was granted in, which a dispatch records.
    pub(crate) fn company(&self) -> &str {
        &self.company
    }

    /// Whether it permits `intent`.
    pub(crate) fn covers(&self, intent: Intent) -> bool {
        self.intent == intent
    }

    /// Fails with [`super::Denied::Mismatch`] unless it permits `intent`.
    pub(crate) fn require(&self, intent: Intent) -> Result<(), super::Denied> {
        if self.covers(intent) {
            Ok(())
        } else {
            Err(super::Denied::Mismatch)
        }
    }

    pub(crate) fn warning(&self) -> Option<&Warning> {
        self.warning.as_ref()
    }
}
