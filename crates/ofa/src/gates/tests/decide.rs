use super::*;
use crate::{
    company::{Action, Company, PermissionLevel},
    policy::{self, Actor, Denied, Intent},
};
use std::sync::Arc;

fn context(levels: &[(Action, PermissionLevel)]) -> policy::Context {
    let company = Company {
        permissions: levels.iter().copied().collect(),
        slug: "shop".into(),
        ..Company::default()
    };
    policy::Context {
        company: Arc::new(company),
        ..policy::Context::default()
    }
}

#[test]
fn the_matrix_level_decides_before_the_policy() {
    let auto = context(&[]);
    assert_eq!(
        crate::gates::decide::decide_with(&auto, &Actor::User, Intent::RunE2e, policy::authorize),
        Decision::Allow
    );
    let confirm = context(&[(Action::CreateFixTask, PermissionLevel::Confirm)]);
    // Even the user waits: the step itself was never clicked.
    assert_eq!(
        crate::gates::decide::decide_with(
            &confirm,
            &Actor::User,
            Intent::CreateFixTask,
            policy::authorize
        ),
        Decision::Confirm
    );
    let deny = context(&[(Action::RunCodeReview, PermissionLevel::Deny)]);
    assert!(matches!(
        crate::gates::decide::decide_with(&deny, &Actor::User, Intent::RunCodeReview, policy::authorize),
        Decision::Deny(reason) if reason.contains("run_code_review")
    ));
}

#[test]
fn a_held_step_is_a_confirmation_and_other_refusals_deny() {
    let auto = context(&[]);
    let held = crate::gates::decide::decide_with(&auto, &Actor::User, Intent::RunE2e, |_, _, _| {
        Err(Denied::NeedsConfirmation { action: "run_e2e" })
    });
    assert_eq!(held, Decision::Confirm);
    let over = crate::gates::decide::decide_with(&auto, &Actor::User, Intent::RunE2e, |_, _, _| {
        Err(Denied::HardBudget {
            spend: 120.,
            hard: 100.,
        })
    });
    assert!(matches!(over, Decision::Deny(reason) if reason.contains("hard budget")));
}
