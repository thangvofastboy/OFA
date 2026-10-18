use super::*;
use proposal::Step;

/// What a plan proposes, briefly: `dispatch #12 ada`, `gates r1`, ...
fn brief(proposals: &[Proposal]) -> Vec<String> {
    proposals
        .iter()
        .map(|proposal| match &proposal.step {
            Step::Dispatch { item, member, .. } => {
                let number = item.rsplit(':').next().unwrap_or_default();
                format!("dispatch #{number} {member}")
            }
            Step::Handoff { run, member, .. } => format!("handoff {run} {member}"),
            Step::RunGates { run, .. } => format!("gates {run}"),
            Step::MarkReady { run, .. } => format!("ready {run}"),
            Step::Merge {
                run,
                number,
                method,
                ..
            } => format!("merge {run} #{number} {method}"),
            Step::Routine { routine, .. } => format!("routine {routine}"),
        })
        .collect()
}

#[test]
fn ready_issues_are_chosen_by_the_documented_rules() {
    let blocked = {
        let mut item = issue(5, &["ready"]);
        item.blocked_by = vec!["4".into()];
        item
    };
    let closed = {
        let mut item = issue(6, &["ready"]);
        item.state = "closed".into();
        item
    };
    let gitlab = {
        let mut item = issue(7, &["Ready"]);
        item.state = "opened".into();
        item
    };
    let dispatched = issue(8, &["ready"]);
    let mut pr = pull(9, "feature");
    pr.labels = vec!["ready".into()];
    let mut company = company();
    company.autopilot.max_concurrent = 10;
    let mut done = run("r8", &dispatched, "8-x");
    done.live = false;
    // Each case: the items, and the issues the plan dispatches.
    let cases: Vec<(&str, Vec<Item>, Vec<&str>)> = vec![
        ("labelled and open", vec![issue(1, &["ready"])], vec!["#1"]),
        ("not labelled", vec![issue(2, &["bug"])], vec![]),
        ("blocked", vec![blocked], vec![]),
        ("closed", vec![closed], vec![]),
        ("GitLab state, any case of label", vec![gitlab], vec!["#7"]),
        ("a run is recorded", vec![dispatched.clone()], vec![]),
        ("a pull request", vec![pr], vec![]),
    ];
    for (name, items, expected) in cases {
        let runs = if name == "a run is recorded" {
            vec![done.clone()]
        } else {
            Vec::new()
        };
        let proposals = plan_for(&company, &[repo(items, runs)]);
        let dispatched: Vec<String> = proposals
            .iter()
            .filter(|proposal| matches!(proposal.step, Step::Dispatch { .. }))
            .filter_map(|proposal| proposal.issue.clone())
            .map(|issue| issue.split(' ').next().unwrap_or_default().to_owned())
            .collect();
        assert_eq!(dispatched, expected, "{name}");
    }
}

#[test]
fn no_ready_labels_means_no_issue_is_ready() {
    let mut company = company();
    company.autopilot.ready_labels.clear();
    let proposals = plan_for(&company, &[repo(vec![issue(1, &["ready"])], Vec::new())]);
    assert!(proposals.is_empty());
}

#[test]
fn a_repository_the_company_does_not_name_is_left_alone() {
    let mut other = repo(vec![issue(1, &["ready"])], Vec::new());
    other.path = "/src/elsewhere".into();
    assert!(plan_for(&company(), &[other.clone()]).is_empty());
    // A company naming no repositories works in every one.
    let mut open = company();
    open.repos.clear();
    assert_eq!(brief(&plan_for(&open, &[other])), ["dispatch #1 ada"]);
}

#[test]
fn dispatches_fill_the_free_slots_round_robin_with_persona_matches_first() {
    let mut company = company();
    company.autopilot.max_concurrent = 3;
    let busy = issue(90, &[]);
    let items = vec![
        issue(1, &["ready"]),
        issue(2, &["ready", "frontend-developer"]),
        issue(3, &["ready"]),
        issue(4, &["ready", "persona:frontend-developer"]),
        busy.clone(),
    ];
    // One agent works, so two of three slots are free.
    let proposals = plan_for(
        &company,
        &[repo(items.clone(), vec![run("r0", &busy, "90-x")])],
    );
    assert_eq!(
        brief(&proposals),
        ["dispatch #1 ada", "dispatch #2 ada"],
        "#2 goes to Ada by persona; turns continue after"
    );
    assert!(proposals[1].reason.contains("persona frontend-developer"));
    assert!(proposals[0].reason.contains("next in turn"));
    // With room for all, members take turns; Rex may not dispatch.
    company.autopilot.max_concurrent = 10;
    let proposals = plan_for(&company, &[repo(items, Vec::new())]);
    assert_eq!(
        brief(&proposals),
        [
            "dispatch #1 ada",
            "dispatch #2 ada",
            "dispatch #3 bob",
            "dispatch #4 ada"
        ]
    );
    assert!(
        proposals
            .iter()
            .all(|proposal| proposal.member() != Some("rex"))
    );
}

#[test]
fn more_urgent_and_older_issues_go_first() {
    let mut company = company();
    company.autopilot.max_concurrent = 1;
    let mut urgent = issue(9, &["ready"]);
    urgent.priority = Some(0);
    let proposals = plan_for(
        &company,
        &[repo(vec![issue(1, &["ready"]), urgent], Vec::new())],
    );
    assert_eq!(brief(&proposals), ["dispatch #9 ada"]);
}

#[test]
fn without_a_member_who_may_dispatch_nothing_is_dispatched() {
    let mut company = company();
    company.agents.retain(|member| member.id == "rex");
    assert!(plan_for(&company, &[repo(vec![issue(1, &["ready"])], Vec::new())]).is_empty());
}

#[test]
fn finished_runs_go_on_to_gates_then_review() {
    let item = issue(1, &[]);
    let finished = |gates: GateProgress| RunFacts {
        live: false,
        finished: true,
        gates,
        ..run("r1", &item, "1-fix")
    };
    let cases = [
        (false, GateProgress::NotStarted, vec!["ready r1"]),
        (true, GateProgress::NotStarted, vec!["gates r1"]),
        (true, GateProgress::Underway, vec![]),
        (true, GateProgress::Passed, vec!["ready r1"]),
    ];
    for (gates, progress, expected) in cases {
        let mut facts = repo(vec![item.clone()], vec![finished(progress)]);
        facts.gates = gates;
        assert_eq!(
            brief(&plan_for(&company(), &[facts])),
            expected,
            "gates {gates}, {progress:?}"
        );
    }
    // Still working, already in review, another application's, or unknown
    // to the ledger: nothing to propose.
    let working = run("r1", &item, "1-fix");
    let reviewed = RunFacts {
        review: Some(ReviewState::NeedsReview),
        ..finished(GateProgress::Passed)
    };
    let foreign = RunFacts {
        owned: false,
        ..finished(GateProgress::Passed)
    };
    let unknown = RunFacts {
        review: None,
        ..finished(GateProgress::Passed)
    };
    for facts in [working, reviewed, foreign, unknown] {
        assert!(plan_for(&company(), &[repo(vec![item.clone()], vec![facts])]).is_empty());
    }
}

#[test]
fn approved_runs_are_merged_only_when_the_company_allows_it() {
    let item = issue(1, &[]);
    let approved = RunFacts {
        live: false,
        finished: true,
        review: Some(ReviewState::Approved),
        ..run("r1", &item, "1-fix")
    };
    let facts = repo(vec![item, pull(41, "1-fix")], vec![approved.clone()]);
    assert!(plan_for(&company(), std::slice::from_ref(&facts)).is_empty());
    let mut company = company();
    company.autopilot.allow_merge = true;
    let proposals = plan_for(&company, &[facts]);
    assert_eq!(brief(&proposals), ["merge r1 #41 squash"]);
    assert_eq!(proposals[0].issue.as_deref(), Some("#41 Pull 41"));
    // No open pull request for the branch: nothing to merge.
    let mut closed = pull(41, "1-fix");
    closed.state = "merged".into();
    let facts = repo(vec![closed], vec![approved]);
    assert!(plan_for(&company, &[facts]).is_empty());
}

#[test]
fn due_routines_are_proposed() {
    let at = chrono::Utc::now();
    let due = [DueRoutine {
        name: "nightly".into(),
        at,
    }];
    let proposals = plan_with(&company(), &[], false, &due, &HashSet::new());
    assert_eq!(brief(&proposals), ["routine nightly"]);
    assert!(
        proposals[0]
            .reason
            .starts_with("Routine nightly came due at")
    );
}

#[test]
fn every_proposal_reads_with_a_reason() {
    let mut company = company();
    company.autopilot.allow_merge = true;
    let item = issue(2, &[]);
    let approved = RunFacts {
        live: false,
        finished: true,
        review: Some(ReviewState::Approved),
        ..run("r2", &item, "2-fix")
    };
    let facts = repo(
        vec![issue(1, &["ready"]), item, pull(5, "2-fix")],
        vec![approved],
    );
    for proposal in plan_for(&company, &[facts]) {
        assert!(!proposal.reason.trim().is_empty(), "{proposal:?}");
        assert!(proposal.repo() == Some(REPO));
    }
}
