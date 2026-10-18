use super::*;
use crate::{
    company::{BranchGlob, Budgets, Company, Member, Permissions, PushScope, RepoRule, Role},
    ledger::ReviewState,
};
use std::{path::PathBuf, sync::Arc};

mod checks;
mod glob;
mod order;
mod push;
mod record;
mod run_budget;
mod spend_cap;

/// A company working in `/src/shop`, whose `main` and `release/*` are
/// protected, with a lead who may do anything but push to protected
/// branches, a developer who may only dispatch, and a reviewer.
pub(super) fn company() -> Company {
    let role = |id: &str, permissions: Permissions| Role {
        id: id.to_owned(),
        name: id.to_owned(),
        permissions,
    };
    let member = |id: &str, role: &str| Member {
        host: None,
        id: id.to_owned(),
        kind: None,
        model: None,
        name: id.to_owned(),
        persona: None,
        reports_to: None,
        role: role.to_owned(),
        tuning: Default::default(),
    };
    Company {
        agents: vec![
            member("ada", "lead"),
            member("bob", "dev"),
            member("rex", "reviewer"),
            member("ghost", "missing"),
        ],
        budgets: Budgets {
            soft_usd: Some(50.),
            hard_usd: Some(100.),
            ..Budgets::default()
        },
        name: "Shop".to_owned(),
        repos: vec![RepoRule {
            path_or_remote: "/src/shop".to_owned(),
            protected: vec![
                BranchGlob("main".to_owned()),
                BranchGlob("release/*".to_owned()),
            ],
            ..RepoRule::default()
        }],
        roles: vec![
            role(
                "lead",
                Permissions {
                    dispatch: true,
                    merge: true,
                    push: PushScope::Unprotected,
                    review: true,
                    spend_cap_usd: Some(20.),
                },
            ),
            role(
                "dev",
                Permissions {
                    dispatch: true,
                    ..Permissions::default()
                },
            ),
            role(
                "reviewer",
                Permissions {
                    review: true,
                    ..Permissions::default()
                },
            ),
        ],
        slug: "shop".to_owned(),
        ..Company::default()
    }
}

/// A context in the company's repository with nothing spent.
pub(super) fn context(company: Company) -> Context {
    Context {
        company: Arc::new(company),
        repo_path: Some(PathBuf::from("/src/shop")),
        spend: Some(0.),
        ..Context::default()
    }
}

pub(super) fn member(id: &str) -> Actor {
    Actor::Member(id.to_owned())
}

/// The implicit company's context: what every user action sees today.
pub(super) fn implicit() -> Context {
    Context {
        company: Arc::new(Company::implicit()),
        ..Context::default()
    }
}

/// Every intent, for checks that must hold for each.
pub(super) const INTENTS: &[Intent] = &[
    Intent::CloseIssue,
    Intent::Comment,
    Intent::CreateFixTask,
    Intent::DeleteWorktree,
    Intent::Dispatch,
    Intent::Merge,
    Intent::OpenPr,
    Intent::PushBranch,
    Intent::Review(Verdict::Ready),
    Intent::Review(Verdict::Approve),
    Intent::Review(Verdict::Changes),
    Intent::RunCodeReview,
    Intent::RunE2e,
    Intent::SendPrompt,
    Intent::Stop,
];

pub(super) fn approved(mut context: Context) -> Context {
    context.review = Some(ReviewState::Approved);
    context
}
