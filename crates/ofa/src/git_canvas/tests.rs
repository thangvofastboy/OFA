use super::*;

#[test]
fn rebase_plan_reordering_and_actions() {
    let mut plan = RebasePlan::new(vec![
        RebaseStep::new("1111111111", "feat: initial commit"),
        RebaseStep::new("2222222222", "fix: small bug"),
        RebaseStep::new("3333333333", "docs: update readme"),
    ]);

    assert_eq!(plan.steps[0].action, RebaseAction::Pick);
    assert_eq!(plan.steps[1].short_hash, "2222222");

    // Reorder step 2 to index 1
    assert!(plan.move_step(2, 1));
    assert_eq!(plan.steps[1].summary, "docs: update readme");

    // Squash step 2 into previous
    assert!(plan.squash_into_previous(2));
    assert_eq!(plan.steps[2].action, RebaseAction::Squash);

    // Validate passes
    assert!(plan.validate().is_ok());

    // Generate git-rebase-todo
    let script = plan.to_git_rebase_todo();
    assert!(script.contains("pick 1111111 feat: initial commit"));
    assert!(script.contains("pick 3333333 docs: update readme"));
    assert!(script.contains("squash 2222222 fix: small bug"));
}

#[test]
fn rebase_plan_first_squash_validation_failure() {
    let mut plan = RebasePlan::new(vec![
        RebaseStep::new("1111111111", "feat: initial"),
        RebaseStep::new("2222222222", "feat: second"),
    ]);

    plan.set_action(0, RebaseAction::Squash);
    assert!(plan.validate().is_err());
}

#[test]
fn compute_git_graph_layout_lanes() {
    // 3 linear commits: C3 -> C2 -> C1
    let commits = vec![
        (
            "c3".to_string(),
            vec!["c2".to_string()],
            "Alice".to_string(),
            "Third".to_string(),
        ),
        (
            "c2".to_string(),
            vec!["c1".to_string()],
            "Bob".to_string(),
            "Second".to_string(),
        ),
        (
            "c1".to_string(),
            vec![],
            "Charlie".to_string(),
            "Initial".to_string(),
        ),
    ];

    let layout = GitGraphLayout::compute_layout(commits);
    assert_eq!(layout.nodes.len(), 3);
    // Linear commits all stay in lane 0
    assert_eq!(layout.nodes[0].lane, 0);
    assert_eq!(layout.nodes[1].lane, 0);
    assert_eq!(layout.nodes[2].lane, 0);
    assert_eq!(layout.max_lanes, 1);
}

#[test]
fn compute_git_graph_merge_layout_lanes() {
    // Merge commit: M -> [C2, B1]
    let commits = vec![
        (
            "m".to_string(),
            vec!["c2".to_string(), "b1".to_string()],
            "Dev".to_string(),
            "Merge branch".to_string(),
        ),
        (
            "c2".to_string(),
            vec!["c1".to_string()],
            "Dev".to_string(),
            "Main branch commit".to_string(),
        ),
        (
            "b1".to_string(),
            vec!["c1".to_string()],
            "Dev".to_string(),
            "Feature branch commit".to_string(),
        ),
        (
            "c1".to_string(),
            vec![],
            "Dev".to_string(),
            "Base commit".to_string(),
        ),
    ];

    let layout = GitGraphLayout::compute_layout(commits);
    assert_eq!(layout.nodes.len(), 4);
    assert!(layout.max_lanes >= 2);
}
