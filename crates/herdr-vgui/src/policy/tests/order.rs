//! When several checks fail, the first in the documented order decides:
//! repository, level, role, protected branch, review gate, concurrency,
//! budget.
use super::*;
use crate::company::{Action, PermissionLevel};

/// A context where every check fails for `member("bob")` merging `main`.
fn everything_wrong() -> Context {
    let mut company = company();
    company.review_gate = true;
    company.permissions = [(Action::Merge, PermissionLevel::Deny)]
        .into_iter()
        .collect();
    let mut context = context(company);
    context.repo_path = Some(PathBuf::from("/src/other"));
    context.branch = Some("main".into());
    context.spend = Some(1000.);
    context.live_runs = 99;
    context
}

/// Fixes the checks one at a time, in order, and expects the next to
/// decide each time.
#[test]
fn checks_run_in_the_documented_order() {
    let mut context = everything_wrong();
    let bob = member("bob");
    assert!(matches!(
        authorize(&context, &bob, Intent::Merge),
        Err(Denied::RepoNotAllowed { .. })
    ));
    context.repo_path = Some(PathBuf::from("/src/shop"));
    assert!(matches!(
        authorize(&context, &bob, Intent::Merge),
        Err(Denied::Forbidden { .. })
    ));
    let mut company = (*context.company).clone();
    company.permissions = [(Action::Merge, PermissionLevel::Auto)]
        .into_iter()
        .collect();
    context.company = Arc::new(company.clone());
    assert!(matches!(
        authorize(&context, &bob, Intent::Merge),
        Err(Denied::RoleLacks {
            permission: "merge",
            ..
        })
    ));
    company.roles[1].permissions.merge = true;
    context.company = Arc::new(company.clone());
    assert!(matches!(
        authorize(&context, &bob, Intent::Merge),
        Err(Denied::Protected { .. })
    ));
    context.branch = Some("feature/x".into());
    assert!(matches!(
        authorize(&context, &bob, Intent::Merge),
        Err(Denied::ReviewRequired { .. })
    ));
    context.review = Some(ReviewState::Approved);
    // A merge neither starts a run nor spends, so it now goes through.
    assert!(authorize(&context, &bob, Intent::Merge).is_ok());
}

#[test]
fn concurrency_comes_before_the_budget() {
    let mut context = context(company());
    context.live_runs = 99;
    context.spend = Some(1000.);
    assert!(matches!(
        authorize(&context, &member("bob"), Intent::Dispatch),
        Err(Denied::Concurrency { .. })
    ));
    context.live_runs = 0;
    assert!(matches!(
        authorize(&context, &member("bob"), Intent::Dispatch),
        Err(Denied::HardBudget { .. })
    ));
}

#[test]
fn the_level_comes_before_the_role() {
    let mut company = company();
    company.permissions = [(Action::Dispatch, PermissionLevel::Deny)]
        .into_iter()
        .collect();
    // rex may not dispatch either, but the matrix answers first.
    assert!(matches!(
        authorize(&context(company), &member("rex"), Intent::Dispatch),
        Err(Denied::Forbidden { .. })
    ));
}
