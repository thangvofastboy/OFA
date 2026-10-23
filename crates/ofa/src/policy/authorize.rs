//! The checks, in the order docs/multi-agent.md gives them: the repository
//! is allowed, the matrix's level, the member's role, protected branches,
//! the review gate, concurrency, then budgets and the role's spend cap.
//! The first that fails decides.
use super::{Actor, Context, Denied, Grant, Intent, Verdict, Warning, glob_matches};
use crate::{
    company::{self, Action, BudgetState, Company, PermissionLevel, PushScope, RepoRef, RepoRule},
    ledger::ReviewState,
};

/// A role permission an intent needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Needs {
    Dispatch,
    Merge,
    Push,
    Review,
}

impl Needs {
    fn held(self, role: &company::Permissions) -> bool {
        match self {
            Self::Dispatch => role.dispatch,
            Self::Merge => role.merge,
            Self::Push => role.push != PushScope::None,
            Self::Review => role.review,
        }
    }

    fn verb(self) -> &'static str {
        match self {
            Self::Dispatch => "dispatch",
            Self::Merge => "merge",
            Self::Push => "push",
            Self::Review => "review",
        }
    }
}

/// Whether `actor` may carry out `intent` in `context`, and the grant that
/// lets it. Pure: callers gather the facts, and [`super::check`] records
/// what this decides.
pub(crate) fn authorize(context: &Context, actor: &Actor, intent: Intent) -> Result<Grant, Denied> {
    let company = &*context.company;
    let user = *actor == Actor::User;
    let repo = RepoRef {
        path: context.repo_path.as_deref(),
        remote: context.repo_remote.as_deref(),
    };
    let rule = company.repo_rule(&repo, context.home.as_deref());
    // Stopping an agent is always allowed wherever it runs.
    if !company.repos.is_empty() && rule.is_none() && intent != Intent::Stop {
        return Err(Denied::RepoNotAllowed {
            company: company.slug.clone(),
        });
    }
    if let Some(action) = intent.action() {
        level(company, rule, action, user)?;
    }
    let role = match actor.member() {
        Some(member) => Some(role(company, member)?),
        None => None,
    };
    if context.own_run && matches!(intent, Intent::Review(Verdict::Approve | Verdict::Changes)) {
        return Err(Denied::OwnRun);
    }
    if let Some((member, permissions)) = role {
        if let Some(needs) = needs(intent, context.own_run)
            && !needs.held(permissions)
        {
            return Err(Denied::RoleLacks {
                member: member.to_owned(),
                permission: needs.verb(),
            });
        }
        if matches!(actor, Actor::Autopilot(_))
            && intent == Intent::Merge
            && !company.autopilot.allow_merge
        {
            return Err(Denied::AutopilotMergeOff);
        }
        if matches!(intent, Intent::Merge | Intent::PushBranch)
            && let Some(branch) = context.branch.as_deref()
            && protected(rule, branch)
            && permissions.push != PushScope::Any
        {
            return Err(Denied::Protected {
                branch: branch.to_owned(),
            });
        }
    }
    if intent == Intent::Merge
        && company.review_gate
        && context.review != Some(ReviewState::Approved)
    {
        return Err(Denied::ReviewRequired {
            state: context.review,
        });
    }
    if !user && intent == Intent::Dispatch {
        let limit = company.autopilot.max_concurrent;
        if context.live_runs >= usize::try_from(limit).unwrap_or(usize::MAX) {
            return Err(Denied::Concurrency { limit });
        }
    }
    let warning = if intent.spends() {
        let capped = match actor.member().or(context.on_behalf_of.as_deref()) {
            Some(member) => Some(self::role(company, member)?),
            None => None,
        };
        budget(context, company, rule, user, capped)?
    } else {
        None
    };
    Ok(Grant::new(
        actor.clone(),
        company.slug.clone(),
        intent,
        warning,
    ))
}

/// Whether the agent of a run may push `context.branch` from its own shell,
/// as the optional pre-push hook asks: `member` is the run's member, if it
/// has one. The hook has no dialog, so the matrix's `push_branch` level
/// refuses only at `deny`; what decides is the role's push scope. A member
/// whose role pushes nothing is refused any branch, one with `unprotected`
/// the company's protected branches, and a run with no member may push
/// any branch but a protected one; only `any` pushes a protected branch.
pub(crate) fn authorize_push(context: &Context, member: Option<&str>) -> Result<Grant, Denied> {
    let company = &*context.company;
    let repo = RepoRef {
        path: context.repo_path.as_deref(),
        remote: context.repo_remote.as_deref(),
    };
    let rule = company.repo_rule(&repo, context.home.as_deref());
    let action = Action::PushBranch;
    if company::level(company, rule, action) == PermissionLevel::Deny {
        return Err(Denied::Forbidden {
            action: action.key(),
        });
    }
    let scope = match member {
        Some(member) => {
            let (member, permissions) = role(company, member)?;
            if !Needs::Push.held(permissions) {
                return Err(Denied::RoleLacks {
                    member: member.to_owned(),
                    permission: Needs::Push.verb(),
                });
            }
            permissions.push
        }
        None => PushScope::Unprotected,
    };
    if let Some(branch) = context.branch.as_deref()
        && protected(rule, branch)
        && scope != PushScope::Any
    {
        return Err(Denied::Protected {
            branch: branch.to_owned(),
        });
    }
    let actor = member.map_or(Actor::User, |member| Actor::Member(member.to_owned()));
    Ok(Grant::new(
        actor,
        company.slug.clone(),
        Intent::PushBranch,
        None,
    ))
}

/// The matrix: `deny` refuses anyone; `confirm` lets the user through,
/// whose dialog was the confirmation, and holds anyone else for one.
fn level(
    company: &Company,
    rule: Option<&RepoRule>,
    action: Action,
    user: bool,
) -> Result<(), Denied> {
    match company::level(company, rule, action) {
        PermissionLevel::Deny => Err(Denied::Forbidden {
            action: action.key(),
        }),
        PermissionLevel::Confirm if !user => Err(Denied::NeedsConfirmation {
            action: action.key(),
        }),
        PermissionLevel::Auto | PermissionLevel::Confirm => Ok(()),
    }
}

fn role<'a>(
    company: &'a Company,
    member: &'a str,
) -> Result<(&'a str, &'a company::Permissions), Denied> {
    let found = company
        .member(member)
        .ok_or_else(|| Denied::UnknownMember {
            member: member.to_owned(),
        })?;
    let role = company
        .role(&found.role)
        .ok_or_else(|| Denied::UnknownRole {
            member: member.to_owned(),
            role: found.role.clone(),
        })?;
    Ok((member, &role.permissions))
}

/// The role permission `intent` needs. Marking one's own run ready for
/// review needs none: that is the working agent's own step.
fn needs(intent: Intent, own_run: bool) -> Option<Needs> {
    match intent {
        Intent::Dispatch | Intent::CreateFixTask | Intent::SendPrompt => Some(Needs::Dispatch),
        Intent::Merge => Some(Needs::Merge),
        Intent::PushBranch => Some(Needs::Push),
        Intent::Review(Verdict::Ready) if own_run => None,
        Intent::Review(_) => Some(Needs::Review),
        Intent::CloseIssue
        | Intent::Comment
        | Intent::DeleteWorktree
        | Intent::ForgetRun
        | Intent::LinearWrite
        | Intent::OpenPr
        | Intent::RunChecks
        | Intent::RunCodeReview
        | Intent::RunE2e
        | Intent::Stop => None,
    }
}

fn protected(rule: Option<&RepoRule>, branch: &str) -> bool {
    rule.is_some_and(|rule| {
        rule.protected
            .iter()
            .any(|glob| glob_matches(&glob.0, branch))
    })
}

/// The share of a role's spend cap at which the warning starts.
const NEAR_CAP: f64 = 0.8;

/// Budgets for an intent that spends: past the hard budget only the user
/// goes on, with a warning; past the soft one the matrix's
/// `spend_over_soft_budget` level applies; then the role's spend cap.
fn budget(
    context: &Context,
    company: &Company,
    rule: Option<&RepoRule>,
    user: bool,
    role: Option<(&str, &company::Permissions)>,
) -> Result<Option<Warning>, Denied> {
    let budgets = &company.budgets;
    let mut warning = None;
    match company::budget_state(budgets, context.spend) {
        BudgetState::OverHard => {
            let (spend, hard) = (
                context.spend.unwrap_or_default(),
                budgets.hard_usd.unwrap_or_default(),
            );
            if !user {
                return Err(Denied::HardBudget { spend, hard });
            }
            warning = Some(Warning::HardBudget { spend, hard });
        }
        BudgetState::OverSoft => level(company, rule, Action::SpendOverSoftBudget, user)?,
        BudgetState::Unknown | BudgetState::Within => {}
    }
    // A run past its own limit, like a company past its hard budget, goes
    // on only at the user's say, with a warning. A dispatch has no run yet.
    if let (Some(cap), Some(spend)) = (budgets.per_run_hard_usd, context.run_spend)
        && spend >= cap
    {
        if !user {
            return Err(Denied::RunBudget { spend, cap });
        }
        warning = warning.or(Some(Warning::RunBudget { spend, cap }));
    }
    if let Some((member, permissions)) = role
        && let (Some(cap), Some(spent)) = (permissions.spend_cap_usd, context.member_spend)
    {
        if spent >= cap {
            if !user {
                return Err(Denied::SpendCap {
                    member: member.to_owned(),
                    cap,
                });
            }
            warning = warning.or(Some(Warning::SpendCap {
                member: member.to_owned(),
                spend: spent,
                cap,
            }));
        } else if spent >= cap * NEAR_CAP {
            warning = warning.or(Some(Warning::SpendCapNear {
                member: member.to_owned(),
                spend: spent,
                cap,
            }));
        }
    }
    Ok(warning)
}
