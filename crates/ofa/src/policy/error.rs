//! Why the policy refused an action. Each is recorded in the run's timeline
//! and shown as it reads here.
use crate::ledger::ReviewState;

#[derive(Clone, Debug, thiserror::Error, PartialEq)]
pub enum Denied {
    // keep-sorted start
    #[error("The company's autopilot may not merge; allow_merge is off")]
    AutopilotMergeOff,
    #[error("{limit} agents already run at once, the company's limit")]
    Concurrency { limit: u32 },
    /// `action` is the matrix's key, such as `merge`.
    #[error("This company denies {action}")]
    Forbidden { action: &'static str },
    #[error("The company spent ${spend:.2}, at or past its hard budget of ${hard:.2}")]
    HardBudget { spend: f64, hard: f64 },
    #[error("This permission was granted for another action")]
    Mismatch,
    #[error("{action} needs the user's confirmation in OFA")]
    NeedsConfirmation { action: &'static str },
    #[error("An agent may not approve or request changes on its own run")]
    OwnRun,
    #[error("{branch} is a protected branch; this member's role may not change it")]
    Protected { branch: String },
    #[error("This repository is not one company {company:?} works in")]
    RepoNotAllowed { company: String },
    #[error("Merging needs an approved review first; this run's review is {}", review_text(*.state))]
    ReviewRequired { state: Option<ReviewState> },
    #[error("Member {member:?}'s role may not {permission}")]
    RoleLacks {
        member: String,
        permission: &'static str,
    },
    #[error("This run spent ${spend:.2}, at or past the company's per-run limit of ${cap:.2}")]
    RunBudget { spend: f64, cap: f64 },
    #[error("Member {member:?} reached its role's spend cap of ${cap:.2}")]
    SpendCap { member: String, cap: f64 },
    #[error("No member {member:?} in this company")]
    UnknownMember { member: String },
    #[error("Member {member:?} has role {role:?}, which this company does not define")]
    UnknownRole { member: String, role: String },
    // keep-sorted end
}

fn review_text(state: Option<ReviewState>) -> &'static str {
    state.map_or("unknown", ReviewState::as_str)
}
