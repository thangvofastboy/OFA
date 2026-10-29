//! What each member of a company is doing now, for the activity chart: a
//! member's open runs (from the ledger) are matched by branch to the
//! workspaces the daemons report, whose agent says whether it is working,
//! waiting for the user, or done. A member with nothing open is free.
use super::model::Company;
use crate::ledger::{OpenRun, ReviewState, StoredMeta};
use chrono::{DateTime, Utc};
use herdr_client::protocol::{AgentStatus, ClientShellWorkspace};

/// One member's state, most pressing first: a member with several runs
/// shows the first of these that any run is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) enum Activity {
    /// An agent of theirs waits for the user's input.
    NeedsYou,
    Working,
    /// A reviewer asked for changes.
    Changes,
    /// Their work waits for a review.
    InReview,
    /// Approved, not merged yet.
    ToMerge,
    /// A run is open but its agent is not working on it.
    Open,
    /// Nothing open.
    Free,
}

impl Activity {
    /// Every state, in the order the chart's legend lists them.
    pub(crate) const ALL: &[Self] = &[
        Self::NeedsYou,
        Self::Working,
        Self::Changes,
        Self::InReview,
        Self::ToMerge,
        Self::Open,
        Self::Free,
    ];

    /// Whether the member has work in hand, as the busy count says.
    pub(crate) fn busy(self) -> bool {
        self != Self::Free
    }
}

/// One member's line of the chart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MemberActivity {
    pub(crate) member: String,
    pub(crate) activity: Activity,
    /// Their open runs.
    pub(crate) runs: usize,
    /// The branch of the run that sets their state.
    pub(crate) branch: Option<String>,
    /// When the run that sets their state was dispatched.
    pub(crate) since: Option<DateTime<Utc>>,
}

pub(super) fn run_activity(run: &StoredMeta, workspaces: &[ClientShellWorkspace]) -> Activity {
    let agent = run.meta.branch.as_deref().and_then(|branch| {
        workspaces
            .iter()
            .filter(|workspace| workspace.branch.as_deref() == Some(branch))
            .map(|workspace| workspace.agent_status)
            .min_by_key(|status| match status {
                AgentStatus::Blocked => 0,
                AgentStatus::Working => 1,
                _ => 2,
            })
    });
    match (agent, run.review) {
        (Some(AgentStatus::Blocked), _) => Activity::NeedsYou,
        (Some(AgentStatus::Working), _) => Activity::Working,
        (_, ReviewState::ChangesRequested) => Activity::Changes,
        (_, ReviewState::NeedsReview) => Activity::InReview,
        (_, ReviewState::Approved) => Activity::ToMerge,
        _ => Activity::Open,
    }
}

/// What every member of `company` is doing, in file order, from their
/// open `runs` and the daemons' `workspaces`.
pub(crate) fn activity(
    company: &Company,
    runs: &[OpenRun],
    workspaces: &[ClientShellWorkspace],
) -> Vec<MemberActivity> {
    company
        .agents
        .iter()
        .map(|member| {
            let theirs: Vec<(Activity, &OpenRun)> = runs
                .iter()
                .filter(|run| run.stored.meta.member_id.as_deref() == Some(member.id.as_str()))
                .map(|run| (run_activity(&run.stored, workspaces), run))
                .collect();
            let top = theirs.iter().min_by_key(|(activity, _)| *activity);
            MemberActivity {
                member: member.id.clone(),
                activity: top.map_or(Activity::Free, |(activity, _)| *activity),
                runs: theirs.len(),
                branch: top.and_then(|(_, run)| run.stored.meta.branch.clone()),
                since: top.and_then(|(_, run)| run.started),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests;
