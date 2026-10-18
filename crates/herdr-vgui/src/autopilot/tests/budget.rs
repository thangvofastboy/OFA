use super::*;
use crate::ledger::TimelineKind;

#[test]
fn over_the_hard_budget_no_new_work_is_proposed() {
    let item = issue(2, &[]);
    let finished = RunFacts {
        live: false,
        finished: true,
        ..run("r2", &item, "2-fix")
    };
    let facts = [repo(vec![issue(1, &["ready"]), item], vec![finished])];
    let due = [DueRoutine {
        name: "nightly".into(),
        at: chrono::Utc::now(),
    }];
    let within = plan_with(&company(), &facts, false, &due, &HashSet::new());
    assert_eq!(within.len(), 3);
    let over = plan_with(&company(), &facts, true, &due, &HashSet::new());
    // Review of work already done still goes on.
    assert_eq!(over.len(), 1);
    assert!(matches!(over[0].step, proposal::Step::MarkReady { .. }));
    assert!(over.iter().all(|proposal| !proposal.dispatches()));
}

#[test]
fn a_budget_pause_is_recorded_once_and_its_end_too() {
    let dir = tempfile::tempdir().unwrap();
    let mut autopilot = Autopilot::new(dir.path().join("ledger.sqlite3"));
    assert_eq!(autopilot.budget("shop", false), None);
    let (kind, reason) = autopilot.budget("shop", true).unwrap();
    assert_eq!(kind, TimelineKind::BudgetPause);
    assert!(reason.contains("hard budget"));
    assert_eq!(autopilot.budget("shop", true), None);
    // Another company pauses on its own.
    assert!(autopilot.budget("lab", true).is_some());
    let (kind, _) = autopilot.budget("shop", false).unwrap();
    assert_eq!(kind, TimelineKind::AutopilotPlan);
    assert_eq!(autopilot.budget("shop", false), None);
}
