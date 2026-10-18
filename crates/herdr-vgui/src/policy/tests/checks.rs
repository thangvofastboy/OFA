//! Each check on its own.
use super::*;
use crate::company::{Action, PermissionLevel};

#[test]
fn the_implicit_company_lets_the_user_do_everything() {
    for &intent in INTENTS {
        let grant = authorize(&implicit(), &Actor::User, intent).unwrap();
        assert!(grant.covers(intent));
        assert_eq!(grant.actor(), &Actor::User);
        assert_eq!(grant.company(), "default");
        assert_eq!(grant.warning(), None);
    }
}

#[test]
fn a_company_with_repositories_refuses_others() {
    let mut context = context(company());
    context.repo_path = Some(PathBuf::from("/src/other"));
    assert_eq!(
        authorize(&context, &Actor::User, Intent::Dispatch),
        Err(Denied::RepoNotAllowed {
            company: "shop".into()
        })
    );
    // Stopping is never held back by where the agent runs.
    assert!(authorize(&context, &Actor::User, Intent::Stop).is_ok());
    context.repo_path = None;
    context.repo_remote = Some("git@github.com:acme/shop.git".into());
    assert!(authorize(&context, &Actor::User, Intent::Dispatch).is_err());
}

#[test]
fn repository_rules_expand_home() {
    let mut company = company();
    company.repos[0].path_or_remote = "~/src/shop".into();
    let mut context = context(company);
    context.repo_path = Some(PathBuf::from("/home/me/src/shop"));
    context.home = Some(PathBuf::from("/home/me"));
    assert!(authorize(&context, &Actor::User, Intent::Dispatch).is_ok());
}

#[test]
fn deny_refuses_everyone_and_confirm_holds_agents() {
    let mut company = company();
    company.permissions = [
        (Action::Dispatch, PermissionLevel::Deny),
        (Action::SendPrompt, PermissionLevel::Confirm),
    ]
    .into_iter()
    .collect();
    let context = context(company);
    for actor in [Actor::User, member("ada")] {
        assert_eq!(
            authorize(&context, &actor, Intent::Dispatch),
            Err(Denied::Forbidden { action: "dispatch" })
        );
    }
    assert!(authorize(&context, &Actor::User, Intent::SendPrompt).is_ok());
    let held = authorize(&context, &member("ada"), Intent::SendPrompt).unwrap_err();
    assert_eq!(
        held,
        Denied::NeedsConfirmation {
            action: "send_prompt"
        }
    );
    assert!(held.to_string().contains("confirmation"));
    // Merge defaults to confirm, so an agent's merge waits for the user.
    assert!(
        authorize(&approved(context.clone()), &member("ada"), Intent::Merge)
            .unwrap_err()
            .to_string()
            .contains("confirmation")
    );
}

#[test]
fn a_repository_override_wins_over_the_company_level() {
    let mut company = company();
    company.permissions = [(Action::Merge, PermissionLevel::Deny)]
        .into_iter()
        .collect();
    company.repos[0].permissions = [(Action::Merge, PermissionLevel::Auto)]
        .into_iter()
        .collect();
    let context = context(company);
    assert!(authorize(&context, &member("ada"), Intent::Merge).is_ok());
}

#[test]
fn roles_limit_what_members_do() {
    let context = context(company());
    assert!(authorize(&context, &member("bob"), Intent::Dispatch).is_ok());
    assert_eq!(
        authorize(&context, &member("bob"), Intent::Review(Verdict::Approve)),
        Err(Denied::RoleLacks {
            member: "bob".into(),
            permission: "review"
        })
    );
    assert!(authorize(&context, &member("rex"), Intent::Review(Verdict::Approve)).is_ok());
    assert_eq!(
        authorize(&context, &member("rex"), Intent::Dispatch),
        Err(Denied::RoleLacks {
            member: "rex".into(),
            permission: "dispatch"
        })
    );
    assert_eq!(
        authorize(&context, &member("nobody"), Intent::Stop),
        Err(Denied::UnknownMember {
            member: "nobody".into()
        })
    );
    assert_eq!(
        authorize(&context, &member("ghost"), Intent::Stop),
        Err(Denied::UnknownRole {
            member: "ghost".into(),
            role: "missing".into()
        })
    );
}

#[test]
fn an_agent_may_mark_its_own_run_ready_but_not_judge_it() {
    let mut context = context(company());
    context.own_run = true;
    // A developer may not review, but may hand its own work over.
    assert!(authorize(&context, &member("bob"), Intent::Review(Verdict::Ready)).is_ok());
    for verdict in [Verdict::Approve, Verdict::Changes] {
        assert_eq!(
            authorize(&context, &member("rex"), Intent::Review(verdict)),
            Err(Denied::OwnRun)
        );
        assert_eq!(
            authorize(&context, &Actor::User, Intent::Review(verdict)),
            Err(Denied::OwnRun)
        );
    }
    context.own_run = false;
    assert!(authorize(&context, &member("bob"), Intent::Review(Verdict::Ready)).is_err());
}

#[test]
fn the_autopilot_merges_only_when_allowed() {
    let mut company = company();
    company.repos[0].permissions = [(Action::Merge, PermissionLevel::Auto)]
        .into_iter()
        .collect();
    let autopilot = Actor::Autopilot("ada".into());
    let context = context(company.clone());
    assert_eq!(
        authorize(&context, &autopilot, Intent::Merge),
        Err(Denied::AutopilotMergeOff)
    );
    company.autopilot.allow_merge = true;
    assert!(authorize(&super::context(company), &autopilot, Intent::Merge).is_ok());
}

#[test]
fn protected_branches_need_a_role_that_pushes_anywhere() {
    let mut company = company();
    company.repos[0].permissions = [
        (Action::Merge, PermissionLevel::Auto),
        (Action::PushBranch, PermissionLevel::Auto),
    ]
    .into_iter()
    .collect();
    let mut context = context(company.clone());
    for (branch, refused) in [("main", true), ("release/2", true), ("feature/x", false)] {
        context.branch = Some(branch.into());
        for intent in [Intent::Merge, Intent::PushBranch] {
            let outcome = authorize(&context, &member("ada"), intent);
            assert_eq!(
                outcome.is_err(),
                refused,
                "{intent:?} into {branch}: {outcome:?}"
            );
        }
        // The user merges through the app's own confirmation.
        assert!(authorize(&context, &Actor::User, Intent::Merge).is_ok());
    }
    context.branch = Some("main".into());
    assert_eq!(
        authorize(&context, &member("ada"), Intent::Merge),
        Err(Denied::Protected {
            branch: "main".into()
        })
    );
    company.roles[0].permissions.push = PushScope::Any;
    let mut context = super::context(company);
    context.branch = Some("main".into());
    assert!(authorize(&context, &member("ada"), Intent::Merge).is_ok());
}

#[test]
fn the_review_gate_needs_an_approved_run() {
    let mut company = company();
    assert!(authorize(&context(company.clone()), &Actor::User, Intent::Merge).is_ok());
    company.review_gate = true;
    let mut context = context(company);
    for state in [
        None,
        Some(ReviewState::Running),
        Some(ReviewState::NeedsReview),
        Some(ReviewState::ChangesRequested),
    ] {
        context.review = state;
        let denied = authorize(&context, &Actor::User, Intent::Merge).unwrap_err();
        assert_eq!(denied, Denied::ReviewRequired { state });
        assert!(denied.to_string().contains("approved review"));
    }
    context.review = Some(ReviewState::Approved);
    assert!(authorize(&context, &Actor::User, Intent::Merge).is_ok());
    // The gate holds merges only.
    context.review = None;
    assert!(authorize(&context, &Actor::User, Intent::Dispatch).is_ok());
}

#[test]
fn concurrency_limits_agents_not_the_user() {
    let mut context = context(company());
    context.live_runs = 2;
    assert_eq!(
        authorize(&context, &member("ada"), Intent::Dispatch),
        Err(Denied::Concurrency { limit: 2 })
    );
    assert!(authorize(&context, &Actor::User, Intent::Dispatch).is_ok());
    // Only starting a run counts against the limit.
    assert!(authorize(&context, &member("ada"), Intent::Stop).is_ok());
    context.live_runs = 1;
    assert!(authorize(&context, &member("ada"), Intent::Dispatch).is_ok());
}

#[test]
fn the_hard_budget_stops_agents_and_warns_the_user() {
    let mut context = context(company());
    context.spend = Some(100.);
    assert_eq!(
        authorize(&context, &member("ada"), Intent::Dispatch),
        Err(Denied::HardBudget {
            spend: 100.,
            hard: 100.
        })
    );
    let grant = authorize(&context, &Actor::User, Intent::Dispatch).unwrap();
    assert_eq!(
        grant.warning(),
        Some(&Warning::OverHardBudget {
            spend: 100.,
            hard: 100.
        })
    );
    // Stopping or reviewing spends nothing, so the budget never blocks it.
    assert!(authorize(&context, &member("ada"), Intent::Stop).is_ok());
    assert!(authorize(&context, &member("rex"), Intent::Review(Verdict::Approve)).is_ok());
}

#[test]
fn past_the_soft_budget_the_matrix_decides() {
    let mut context = context(company());
    context.spend = Some(60.);
    // spend_over_soft_budget defaults to confirm.
    assert!(
        authorize(&context, &member("ada"), Intent::Dispatch)
            .unwrap_err()
            .to_string()
            .contains("confirmation")
    );
    assert!(authorize(&context, &Actor::User, Intent::Dispatch).is_ok());
    let mut company = company();
    company.permissions = [(Action::SpendOverSoftBudget, PermissionLevel::Auto)]
        .into_iter()
        .collect();
    let mut context = super::context(company);
    context.spend = Some(60.);
    assert!(authorize(&context, &member("ada"), Intent::Dispatch).is_ok());
}

#[test]
fn the_role_spend_cap_holds_members() {
    let mut context = context(company());
    context.member_spend = Some(20.);
    assert_eq!(
        authorize(&context, &member("ada"), Intent::Dispatch),
        Err(Denied::SpendCap {
            member: "ada".into(),
            cap: 20.
        })
    );
    context.member_spend = Some(19.99);
    assert!(authorize(&context, &member("ada"), Intent::Dispatch).is_ok());
}

#[test]
fn a_grant_covers_only_its_intent() {
    let grant = authorize(&implicit(), &Actor::User, Intent::Dispatch).unwrap();
    assert!(grant.require(Intent::Dispatch).is_ok());
    assert_eq!(grant.require(Intent::Merge), Err(Denied::Mismatch));
    assert!(!grant.covers(Intent::Stop));
}
