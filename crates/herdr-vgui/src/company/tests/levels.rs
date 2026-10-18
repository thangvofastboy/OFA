use super::*;
use std::path::Path;

#[test]
fn defaults_are_safe() {
    let company = Company::implicit();
    for action in [
        Action::Dispatch,
        Action::SendPrompt,
        Action::CreateFixTask,
        Action::RunE2e,
        Action::RunCodeReview,
        Action::StopAgent,
    ] {
        assert_eq!(
            level(&company, None, action),
            PermissionLevel::Auto,
            "{action:?}"
        );
    }
    for action in [
        Action::PushBranch,
        Action::OpenPr,
        Action::Merge,
        Action::CloseIssue,
        Action::DeleteWorktree,
        Action::SpendOverSoftBudget,
    ] {
        assert_eq!(
            level(&company, None, action),
            PermissionLevel::Confirm,
            "{action:?}"
        );
    }
}

#[test]
fn repository_overrides_win_then_the_company_then_defaults() {
    let company = parse(FULL).unwrap();
    let shop = &company.repos[0];
    let api = &company.repos[1];
    assert_eq!(
        level(&company, Some(shop), Action::Merge),
        PermissionLevel::Auto
    );
    assert_eq!(
        level(&company, Some(api), Action::Merge),
        PermissionLevel::Deny
    );
    assert_eq!(level(&company, None, Action::Merge), PermissionLevel::Deny);
    assert_eq!(
        level(&company, Some(shop), Action::PushBranch),
        PermissionLevel::Auto
    );
    assert_eq!(
        level(&company, Some(shop), Action::OpenPr),
        PermissionLevel::Confirm
    );
}

#[test]
fn every_action_key_round_trips_and_is_unique() {
    let mut keys = std::collections::HashSet::new();
    for action in Action::ALL {
        assert!(keys.insert(action.key()), "{}", action.key());
        assert_eq!(Action::parse(action.key()), Some(*action));
        assert!(action.selector().ends_with(action.key()));
    }
    for level in PermissionLevel::ALL {
        assert_eq!(PermissionLevel::parse(level.key()), Some(level));
    }
}

#[test]
fn rules_name_repositories_by_path_or_remote() {
    let company = parse(FULL).unwrap();
    let home = Path::new("/home/me");
    let by_path = RepoRef {
        path: Some(Path::new("/home/me/src/shop/")),
        remote: None,
    };
    assert_eq!(
        company
            .repo_rule(&by_path, Some(home))
            .unwrap()
            .path_or_remote,
        "~/src/shop"
    );
    for remote in [
        "git@github.com:acme/api.git",
        "https://github.com/Acme/API",
        "ssh://git@github.com:22/acme/api.git",
    ] {
        let found = company.repo_rule(
            &RepoRef {
                path: Some(Path::new("/elsewhere")),
                remote: Some(remote),
            },
            Some(home),
        );
        assert_eq!(
            found.unwrap().path_or_remote,
            "github.com/acme/api",
            "{remote}"
        );
    }
    assert!(
        company
            .repo_rule(
                &RepoRef {
                    path: Some(Path::new("/home/me/src/shopping")),
                    remote: Some("https://github.com/acme/apis"),
                },
                Some(home)
            )
            .is_none()
    );
}

#[test]
fn owner_and_repository_alone_match_any_host() {
    let mut company = Company::implicit();
    company.repos.push(RepoRule {
        path_or_remote: "acme/api".into(),
        ..RepoRule::default()
    });
    let found = |remote| {
        company
            .repo_rule(
                &RepoRef {
                    path: None,
                    remote: Some(remote),
                },
                None,
            )
            .is_some()
    };
    assert!(found("https://gitlab.example.com/acme/api.git"));
    assert!(!found("https://github.com/other/acme/api-x"));
}

#[test]
fn goals_prefer_the_repository_then_the_company() {
    let company = parse(FULL).unwrap();
    let home = Some(Path::new("/home/me"));
    let shop = RepoRef {
        path: Some(Path::new("/home/me/src/shop")),
        remote: None,
    };
    assert_eq!(
        company.goal_for(&shop, home),
        Some("Checkout must stay fast")
    );
    assert_eq!(
        company.goal_for(&RepoRef::default(), home),
        Some("Ship a fast storefront")
    );
    assert_eq!(Company::implicit().goal_for(&shop, home), None);
}

#[test]
fn budget_states_warn_from_the_soft_budget() {
    let budgets = model::Budgets {
        soft_usd: Some(10.),
        hard_usd: Some(20.),
        ..model::Budgets::default()
    };
    assert_eq!(budget_state(&budgets, None), budget::BudgetState::Unknown);
    assert_eq!(
        budget_state(&budgets, Some(5.)),
        budget::BudgetState::Within
    );
    assert_eq!(
        budget_state(&budgets, Some(10.)),
        budget::BudgetState::OverSoft
    );
    assert_eq!(
        budget_state(&budgets, Some(25.)),
        budget::BudgetState::OverHard
    );
    assert!(budget_state(&budgets, Some(10.)).warns());
    assert_eq!(
        budget_state(&model::Budgets::default(), Some(99.)),
        budget::BudgetState::Unknown
    );
}

#[test]
fn slugs_come_from_names() {
    assert_eq!(slug_for("Acme Shop!"), "acme-shop");
    assert_eq!(slug_for("  "), "company");
    assert_eq!(slug_for("Default"), "company-default");
    assert!(valid_id(&slug_for(&"x".repeat(200))));
}
