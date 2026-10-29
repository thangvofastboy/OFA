//! The workflow board: every run of a company's members as a card in the
//! column of the stage it is at, from the agent working on it to merged,
//! with how far along the way from dispatch to merge it is. Open runs get
//! their stage the way the activity chart does (`activity`); runs merged
//! lately make the Done column.
use super::{Activity, Company, activity::run_activity};
use crate::ledger::OpenRun;
use herdr_client::protocol::ClientShellWorkspace;

/// A board column, in the order the board shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Stage {
    /// The agent works on it.
    Working,
    /// The agent waits for the user.
    NeedsYou,
    /// Dispatched, but its agent is not working on it.
    Idle,
    /// A reviewer asked for changes.
    Changes,
    InReview,
    /// Approved, not merged yet.
    ToMerge,
    /// Merged lately.
    Done,
}

/// The steps from dispatch to merge a card's progress bar shows.
pub(crate) const STEPS: usize = 5;

impl Stage {
    /// Every column, left to right.
    pub(crate) const ALL: &[Self] = &[
        Self::Working,
        Self::NeedsYou,
        Self::Idle,
        Self::Changes,
        Self::InReview,
        Self::ToMerge,
        Self::Done,
    ];

    /// How many of the [`STEPS`] (dispatched, worked on, reviewed,
    /// approved, merged) the run has reached.
    pub(crate) fn reached(self) -> usize {
        match self {
            Self::Working | Self::NeedsYou | Self::Idle | Self::Changes => 2,
            Self::InReview => 3,
            Self::ToMerge => 4,
            Self::Done => 5,
        }
    }

    /// The member state the stage shows as, for its colour and name; none
    /// for Done.
    pub(crate) fn activity(self) -> Option<Activity> {
        match self {
            Self::Working => Some(Activity::Working),
            Self::NeedsYou => Some(Activity::NeedsYou),
            Self::Idle => Some(Activity::Open),
            Self::Changes => Some(Activity::Changes),
            Self::InReview => Some(Activity::InReview),
            Self::ToMerge => Some(Activity::ToMerge),
            Self::Done => None,
        }
    }

    fn of(activity: Activity) -> Self {
        match activity {
            Activity::NeedsYou => Self::NeedsYou,
            Activity::Working => Self::Working,
            Activity::Changes => Self::Changes,
            Activity::InReview => Self::InReview,
            Activity::ToMerge => Self::ToMerge,
            Activity::Open | Activity::Free => Self::Idle,
        }
    }
}

/// One run on the board.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Card {
    pub(crate) stage: Stage,
    pub(crate) run: OpenRun,
}

impl Card {
    /// The member the run works as.
    pub(crate) fn member(&self) -> &str {
        self.run
            .stored
            .meta
            .member_id
            .as_deref()
            .unwrap_or_default()
    }
}

/// The cards of `company`'s members: their `open` runs at their stage, then
/// the runs they got merged lately (`done`), each list in the order given.
/// Runs of members no longer in the company are left out.
pub(crate) fn board(
    company: &Company,
    open: &[OpenRun],
    done: &[OpenRun],
    workspaces: &[ClientShellWorkspace],
) -> Vec<Card> {
    let known = |run: &&OpenRun| {
        run.stored
            .meta
            .member_id
            .as_deref()
            .is_some_and(|member| company.member(member).is_some())
    };
    let open = open.iter().filter(known).map(|run| Card {
        stage: Stage::of(run_activity(&run.stored, workspaces)),
        run: run.clone(),
    });
    let done = done.iter().filter(known).map(|run| Card {
        stage: Stage::Done,
        run: run.clone(),
    });
    open.chain(done).collect()
}

#[cfg(test)]
mod tests;
