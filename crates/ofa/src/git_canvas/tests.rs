#![allow(clippy::unwrap_used)]

use crate::git_canvas::{GitGraphLayout, read};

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

#[test]
fn read_lists_the_newest_commit_first_with_its_author_and_summary() -> crate::Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args(["-c", "user.name=Ada", "-c", "user.email=ada@example.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?} failed");
        String::from_utf8(output.stdout).unwrap()
    };
    git(&["init", "-q"]);
    for message in ["first", "second"] {
        std::fs::write(dir.path().join(message), message).unwrap();
        git(&["add", message]);
        git(&["commit", "-q", "-m", message]);
    }
    let checkout = dir.path().to_str().unwrap();
    let layout = read(checkout, &|| false)?;
    let summaries: Vec<_> = layout
        .nodes
        .iter()
        .map(|node| node.summary.as_str())
        .collect();
    assert_eq!(summaries, ["second", "first"]);
    assert_eq!(layout.nodes[0].author, "Ada");
    assert_eq!(layout.nodes[0].parents, [layout.nodes[1].hash.clone()]);
    assert!(layout.nodes[1].parents.is_empty());
    assert_eq!(layout.max_lanes, 1);
    Ok(())
}
