use super::*;
use crate::company::{Action, PermissionLevel, RepoRule};

/// A company that allows only `github.com/acme/shop`, by remote.
fn by_remote() -> Company {
    Company {
        repos: vec![RepoRule {
            path_or_remote: "github.com/acme/shop".into(),
            ..RepoRule::default()
        }],
        slug: "acme".into(),
        ..Company::implicit()
    }
}

#[test]
fn a_company_rule_naming_only_the_remote_lets_the_root_start() {
    let fixture = Fixture::new("");
    let mut request = fixture.start_request(limits(3, 12, 2));
    request.company = Arc::new(by_remote());
    let refused = fixture.with(|env| start(env, &request)).unwrap_err();
    assert!(matches!(refused, Error::Policy(_)), "{refused:?}");
    request.repo_remote = Some("git@github.com:acme/shop.git".into());
    let started = fixture.with(|env| start(env, &request)).unwrap();
    assert_eq!(fixture.task(started.id).state, TaskState::Running);
}

#[test]
fn past_the_soft_budget_the_matrix_decides_for_the_user() {
    let fixture = Fixture::new("");
    let mut company = Company::implicit();
    company.budgets.soft_usd = Some(50.);
    company.permissions = [(Action::SpendOverSoftBudget, PermissionLevel::Deny)]
        .into_iter()
        .collect();
    let mut request = fixture.start_request(limits(3, 12, 2));
    request.company = Arc::new(company);
    request.spend = Some(60.);
    let refused = fixture.with(|env| start(env, &request)).unwrap_err();
    assert!(
        matches!(
            refused,
            Error::Policy(crate::policy::Denied::Forbidden { .. })
        ),
        "{refused:?}"
    );
    assert!(fixture.calls().is_empty());
    // Within the soft budget nothing is asked.
    request.spend = Some(10.);
    let started = fixture.with(|env| start(env, &request)).unwrap();
    assert_eq!(started.warning, None);
}

#[test]
fn past_the_hard_budget_the_user_starts_with_a_warning() {
    let fixture = Fixture::new("");
    let mut company = Company::implicit();
    company.budgets.hard_usd = Some(100.);
    let mut request = fixture.start_request(limits(3, 12, 2));
    request.company = Arc::new(company);
    request.spend = Some(120.);
    let started = fixture.with(|env| start(env, &request)).unwrap();
    assert!(
        started
            .warning
            .as_deref()
            .is_some_and(|warning| warning.contains("hard budget")),
        "{started:?}"
    );
}

#[test]
fn every_task_of_the_tree_keeps_the_roots_company() {
    let fixture = Fixture::new("");
    let mut request = fixture.start_request(limits(3, 12, 2));
    request.company = Arc::new(Company {
        slug: "acme".into(),
        ..Company::implicit()
    });
    fixture.with(|env| start(env, &request)).unwrap();
    let child = fixture.spawn("p1", role("code", "a")).unwrap();
    let grandchild = fixture
        .spawn(child.pane.as_deref().unwrap(), role("code", "b"))
        .unwrap();
    let calls = fixture.calls();
    for (id, pane) in [(1, "p1"), (child.id, "p2"), (grandchild.id, "p3")] {
        // Guarded with the root's company before its agent starts.
        let guarded = calls
            .iter()
            .position(|call| *call == format!("guard acme task-{id}"))
            .unwrap();
        let started = calls
            .iter()
            .position(|call| {
                call.starts_with("agent start") && call.contains(&format!("--pane {pane} "))
            })
            .unwrap();
        assert!(guarded < started, "{calls:#?}");
    }
}

#[test]
fn a_tilde_repo_rule_matches_without_a_claude_swap_home() {
    let mut fixture = Fixture::new("");
    let mut request = fixture.start_request(limits(3, 12, 2));
    request.company = Arc::new(Company {
        repos: vec![RepoRule {
            path_or_remote: "~/app".into(),
            ..RepoRule::default()
        }],
        slug: "acme".into(),
        ..Company::implicit()
    });
    let refused = fixture.with(|env| start(env, &request)).unwrap_err();
    assert!(matches!(refused, Error::Policy(_)), "{refused:?}");
    // The repository is `app` under the fixture's directory.
    fixture.policy_home = fixture.repo.parent().map(Path::to_path_buf);
    assert!(fixture.profiles.is_none());
    let started = fixture.with(|env| start(env, &request)).unwrap();
    assert_eq!(fixture.task(started.id).state, TaskState::Running);
}
