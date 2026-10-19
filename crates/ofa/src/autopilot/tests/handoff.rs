use super::*;
use crate::company::Handoff;
use proposal::Step;

/// Ada's run `r1` on issue 1 has finished; Ada hands off to Rex's review
/// (Rex may not dispatch, so Bob stands in as the reviewer).
fn setup() -> (Company, Item) {
    let mut company = company();
    company.handoffs = vec![Handoff {
        from: "ada".into(),
        to: "bob".into(),
    }];
    (company, issue(1, &[]))
}

fn finished(item: &Item) -> RunFacts {
    RunFacts {
        member: Some("ada".into()),
        live: false,
        finished: true,
        ..run("r1", item, "agent/one")
    }
}

fn handoffs(proposals: &[Proposal]) -> Vec<&Proposal> {
    proposals
        .iter()
        .filter(|proposal| matches!(proposal.step, Step::Handoff { .. }))
        .collect()
}

#[test]
fn a_finished_run_hands_its_branch_to_the_reviewer() {
    let (company, item) = setup();
    let plan = plan_for(&company, &[repo(vec![item.clone()], vec![finished(&item)])]);
    let found = handoffs(&plan);
    assert_eq!(found.len(), 1);
    let Step::Handoff {
        run,
        branch,
        member,
        item: key,
        ..
    } = &found[0].step
    else {
        unreachable!();
    };
    assert_eq!(
        (run.as_str(), branch.as_str(), member.as_str()),
        ("r1", "agent/one", "bob")
    );
    assert_eq!(key, &item.key.canonical());
    assert_eq!(found[0].member(), Some("bob"));
    assert!(found[0].dispatches());
    assert_eq!(
        found[0].actions(),
        Some(&[crate::company::Action::Dispatch][..])
    );
}

#[test]
fn nothing_is_handed_off_while_the_agent_works_or_for_other_members() {
    let (company, item) = setup();
    let mut live = finished(&item);
    live.live = true;
    live.finished = false;
    assert!(handoffs(&plan_for(&company, &[repo(vec![item.clone()], vec![live])])).is_empty());
    let mut other = finished(&item);
    other.member = Some("bob".into());
    assert!(
        handoffs(&plan_for(
            &company,
            &[repo(vec![item.clone()], vec![other])]
        ))
        .is_empty()
    );
    let mut unowned = finished(&item);
    unowned.owned = false;
    assert!(
        handoffs(&plan_for(
            &company,
            &[repo(vec![item.clone()], vec![unowned])]
        ))
        .is_empty()
    );
    assert!(
        handoffs(&plan_for(
            &Company {
                handoffs: vec![],
                ..company
            },
            &[repo(vec![item.clone()], vec![finished(&item)])]
        ))
        .is_empty()
    );
}

#[test]
fn gates_come_first_and_a_reviewer_already_on_the_item_is_not_asked_again() {
    let (company, item) = setup();
    let mut facts = repo(vec![item.clone()], vec![finished(&item)]);
    facts.gates = true;
    assert!(handoffs(&plan_for(&company, std::slice::from_ref(&facts))).is_empty());
    facts.runs[0].gates = GateProgress::Passed;
    assert_eq!(
        handoffs(&plan_for(&company, std::slice::from_ref(&facts))).len(),
        1
    );
    let reviewer = RunFacts {
        member: Some("bob".into()),
        ..run("r2", &item, "agent/review-one")
    };
    facts.runs.push(reviewer);
    assert!(handoffs(&plan_for(&company, &[facts])).is_empty());
}

#[test]
fn a_member_who_may_not_dispatch_cannot_be_the_target_and_the_budget_pauses_it() {
    let (mut company, item) = setup();
    company.handoffs[0].to = "rex".into();
    let facts = repo(vec![item.clone()], vec![finished(&item)]);
    assert!(handoffs(&plan_for(&company, std::slice::from_ref(&facts))).is_empty());
    company.handoffs[0].to = "bob".into();
    let paused = plan_with(&company, &[facts], true, &[], &HashSet::new());
    assert!(handoffs(&paused).is_empty());
}
