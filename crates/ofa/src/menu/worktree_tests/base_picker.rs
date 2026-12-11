use super::*;
use crate::repo_items::BaseBranch;

#[test]
fn base_branch_matching_filters_by_name_and_short_hash() {
    let branch = BaseBranch {
        name: "release/v2.0".into(),
        hash: "abcdef0123456789abcdef0123456789abcdef01".into(),
    };
    assert!(branch.matches("release"));
    assert!(branch.matches("abcdef0"));
    assert!(!branch.matches("main"));
}

#[gpui::test]
fn picking_base_branch_sets_pinned_commit_hash_and_clearing_returns_head(
    cx: &mut gpui::TestAppContext,
) {
    let snapshot = sidebar::layout_tests::snapshot(7);
    let (view, cx) = cx.add_window_view(sidebar::layout_tests::fixture_window);
    let branch = BaseBranch {
        name: "main".into(),
        hash: "0123456789abcdef0123456789abcdef01234567".into(),
    };
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.menu.target = Some(crate::menu::workspace::WorkspaceTarget::new(
                &snapshot,
                &snapshot.workspaces[3],
            ));
            let base = view.init_worktree_base(window, cx);
            view.menu.worktree_base = Some(base);
            view.choose_worktree_base(Some(branch.clone()), window, cx);
            let target = view.menu.target.as_ref().unwrap();
            let (_, params) = target
                .request(&snapshot, WorkspaceAction::NewWorktree, "feat/x")
                .unwrap();
            assert_eq!(params["base"], branch.hash);

            view.choose_worktree_base(None, window, cx);
            let target = view.menu.target.as_ref().unwrap();
            let (_, params) = target
                .request(&snapshot, WorkspaceAction::NewWorktree, "feat/x")
                .unwrap();
            assert_eq!(params["base"], "HEAD");
        });
    });
}
