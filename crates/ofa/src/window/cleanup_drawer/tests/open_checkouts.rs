//! A worktree in an open checkout starts unticked, as the drawer says.
use super::*;

#[test]
fn a_worktree_a_pane_or_the_focus_is_in_starts_unticked() {
    let mut report = report(local_docker(DockerItems::default()));
    let mut focused = removable("focused", "/w/focused");
    focused.focused = true;
    report.worktrees.workspaces = vec![
        removable("here", "/w/here"),
        focused,
        removable("done", "/w/done"),
    ];
    let listing = Listing::new(&report, &[PathBuf::from("/w/here/src")]);
    let ticked: Vec<String> = listing
        .chosen()
        .iter()
        .map(|item| rows::label(item.target()))
        .collect();
    assert_eq!(ticked, ["done"]);
    for label in ["here", "focused"] {
        let line = listing
            .groups
            .iter()
            .flat_map(|group| &group.lines)
            .find(|line| line.label == label)
            .unwrap();
        assert!(line.open && line.item.is_some(), "{label}");
    }
}
