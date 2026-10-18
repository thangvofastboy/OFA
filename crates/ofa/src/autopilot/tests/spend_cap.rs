use super::*;
use crate::company::Handoff;
use proposal::Step;

fn dispatched(proposals: &[Proposal]) -> Vec<String> {
    proposals
        .iter()
        .filter_map(|proposal| match &proposal.step {
            Step::Dispatch { member, .. } | Step::Handoff { member, .. } => Some(member.clone()),
            _ => None,
        })
        .collect()
}

fn plan_capped(company: &Company, repos: &[RepoFacts], capped: &[&str]) -> Vec<Proposal> {
    let capped: HashSet<String> = capped.iter().map(|id| (*id).to_owned()).collect();
    plan::plan(&AutopilotInput {
        company,
        home: None,
        repos,
        over_budget: false,
        capped: &capped,
        routines_due: &[],
        snoozed: &HashSet::new(),
    })
}

#[test]
fn a_member_at_its_cap_gets_no_new_work() {
    let company = company();
    let repos = [repo(
        vec![issue(1, &["ready"]), issue(2, &["ready"])],
        vec![],
    )];
    let open = dispatched(&plan_capped(&company, &repos, &[]));
    assert_eq!(open.len(), 2);
    let after = dispatched(&plan_capped(&company, &repos, &["ada"]));
    assert!(!after.is_empty() && after.iter().all(|member| member == "bob"));
    assert!(dispatched(&plan_capped(&company, &repos, &["ada", "bob"])).is_empty());
}

#[test]
fn a_capped_reviewer_is_not_handed_a_branch() {
    let mut company = company();
    company.handoffs = vec![Handoff {
        from: "ada".into(),
        to: "bob".into(),
    }];
    let item = issue(1, &[]);
    let finished = RunFacts {
        member: Some("ada".into()),
        live: false,
        finished: true,
        ..run("r1", &item, "agent/one")
    };
    let repos = [repo(vec![item], vec![finished])];
    assert_eq!(dispatched(&plan_capped(&company, &repos, &[])), ["bob"]);
    assert!(dispatched(&plan_capped(&company, &repos, &["bob"])).is_empty());
}
