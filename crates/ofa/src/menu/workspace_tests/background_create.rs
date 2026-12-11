use super::*;
use crate::menu::workspace::creations::PendingCreation;

#[gpui::test]
fn background_worktree_creation_focuses_workspace_and_reports_errors(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = cx.add_window_view(sidebar::layout_tests::fixture_window);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let mut snapshot = sidebar::layout_tests::snapshot(7);
            snapshot.boot_id = "boot-bg".into();
            let endpoint_id = view.endpoints[0].id.clone();
            view.live.snapshot = Some(std::sync::Arc::new(snapshot.clone()));
            view.live.status = crate::state::ConnectionStatus::Connected;
            view.endpoints[0].live = view.live.clone();
            view.collapsed_repos
                .insert(sidebar::layout_tests::REPO_KEY.to_owned());

            view.pending_creations.push(PendingCreation {
                request_id: "bg-1".into(),
                endpoint_id: endpoint_id.clone(),
                generation: view.endpoints[0].generation,
                boot_id: "boot-bg".into(),
                repo_key: Some(sidebar::layout_tests::REPO_KEY.to_owned()),
                repo_label: "agent-launcher".into(),
                label: "feature/bg".into(),
                dispatch_repo: None,
                endpoint_target: (view.selection_epoch, view.endpoints[0].generation),
                target_worktree: snapshot.workspaces[3].worktree.clone(),
            });

            // An unrelated dialog answer does not resolve or drop the background creation.
            view.live.dialog_response = Some((
                "other".into(),
                Some(Ok(
                    serde_json::json!({"result":{"type":"worktree_created","workspace":{"workspace_id":"wrong"}}}),
                )),
            ));
            view.update_workspace_dialog(window, cx);
            assert_eq!(view.pending_creations.len(), 1);
            assert!(view.pending_navigation.is_none());

            // Matching worktree_response resolves the creation, unfolds the group, and focuses the new workspace.
            view.live.worktree_response = Some((
                "bg-1".into(),
                Some(Ok(
                    serde_json::json!({"result":{"type":"worktree_created","workspace":{"workspace_id":"w9"},"tab":{"tab_id":"t9"}}}),
                )),
            ));
            view.update_workspace_dialog(window, cx);
            assert!(view.pending_creations.is_empty());
            assert!(view.live.worktree_response.is_none());
            assert!(view.collapsed_repos.is_empty());
            assert_eq!(
                view.pending_navigation,
                Some(crate::NavigationTarget::Workspace("w9".into()))
            );

            // An error answer clears the pending creation and surfaces a flash instead of leaving stale state.
            view.flash = None;
            view.pending_creations.push(PendingCreation {
                request_id: "bg-2".into(),
                endpoint_id,
                generation: view.endpoints[0].generation,
                boot_id: "boot-bg".into(),
                repo_key: None,
                repo_label: "agent-launcher".into(),
                label: "feature/fail".into(),
                dispatch_repo: None,
                endpoint_target: (view.selection_epoch, view.endpoints[0].generation),
                target_worktree: None,
            });
            view.live.worktree_response = Some((
                "bg-2".into(),
                Some(Ok(
                    serde_json::json!({"error":{"code":"worktree_create_failed","message":"already exists"}}),
                )),
            ));
            view.update_workspace_dialog(window, cx);
            assert!(view.pending_creations.is_empty());
            assert!(view.flash.is_some());
        });
    });
}
