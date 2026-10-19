use super::*;
use crate::autopilot::auto::unasked;
use crate::company::{Action, PermissionLevel};
use proposal::Step;

fn proposal(step: Step) -> Proposal {
    Proposal::new(step, "why".into(), None)
}

fn dispatch() -> Proposal {
    proposal(Step::Dispatch {
        repo: REPO.into(),
        item: "github:acme/shop:1".into(),
        member: "ada".into(),
        persona: None,
    })
}

fn merge() -> Proposal {
    proposal(Step::Merge {
        repo: REPO.into(),
        run: "r1".into(),
        branch: "1-x".into(),
        number: 1,
        method: "squash".into(),
    })
}

fn gates() -> Proposal {
    proposal(Step::RunGates {
        repo: REPO.into(),
        run: "r1".into(),
    })
}

#[test]
fn only_auto_level_actions_run_unasked() {
    let company = company();
    // Defaults: dispatch and gates are auto, merge is confirm.
    assert!(unasked(&company, &dispatch(), None));
    assert!(unasked(&company, &gates(), None));
    assert!(!unasked(&company, &merge(), None));
}

#[test]
fn a_confirm_or_deny_level_keeps_a_proposal_waiting() {
    for level in [PermissionLevel::Confirm, PermissionLevel::Deny] {
        let mut company = company();
        company.permissions = [(Action::RunCodeReview, level)].into_iter().collect();
        assert!(!unasked(&company, &gates(), None), "{level:?}");
        assert!(unasked(&company, &dispatch(), None));
    }
}

#[test]
fn a_repository_rule_overrides_the_company_level() {
    let mut company = company();
    company.repos[0].permissions = [(Action::Merge, PermissionLevel::Auto)]
        .into_iter()
        .collect();
    assert!(unasked(&company, &merge(), None));
    company.permissions = [(Action::Dispatch, PermissionLevel::Confirm)]
        .into_iter()
        .collect();
    assert!(!unasked(&company, &dispatch(), None));
}

#[test]
fn a_routine_dialog_and_marking_ready_are_decided_by_kind() {
    let company = company();
    let routine = proposal(Step::Routine {
        routine: "nightly".into(),
        due: chrono::Utc::now(),
    });
    assert!(!unasked(&company, &routine, None));
    let ready = proposal(Step::MarkReady {
        repo: REPO.into(),
        run: "r1".into(),
    });
    assert!(unasked(&company, &ready, None));
}

#[test]
fn the_mode_round_trips_and_only_auto_acts() {
    for mode in AutopilotMode::ALL {
        assert_eq!(AutopilotMode::parse(mode.key()), mode);
    }
    assert!(AutopilotMode::Auto.acts() && AutopilotMode::Auto.proposes());
    assert!(!AutopilotMode::Supervised.acts());
    assert!(!AutopilotMode::Off.proposes());
}
