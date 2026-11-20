use super::*;
use crate::merged_cleanup::tests::{clean, drawer_probe, probing, removing, seed_merged};

#[gpui::test]
fn a_drawer_removal_goes_out_once_and_the_automatic_cleanup_waits_on_it(
    cx: &mut gpui::TestAppContext,
) {
    let (fixture, cx) = cx.add_window_view(|window, cx| {
        Fixture(cx.new(|cx| crate::sidebar::layout_tests::fixture_window(window, cx)))
    });
    let view = fixture.update(cx, |fixture, _| fixture.0.clone());
    let (endpoint, mut server) = connected_endpoint("cleanup-removal");
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.endpoints.truncate(1);
            view.endpoints[0] = endpoint;
            view.selected_endpoint = 0;
            view.options = ConnectOptions::default();
            view.reset_selected(cx);
            view.activation_deadline = None;
            view.live.activation = None;
            view.live.local_daemon_peer = true;
            let live = Arc::make_mut(view.live.snapshot.as_mut().unwrap());
            live.focused_workspace_id = None;
            for workspace in &mut live.workspaces {
                workspace.agent_status = AgentStatus::Idle;
                // Only an absolute repository names a local checkout.
                if let Some(tree) = workspace.worktree.as_mut() {
                    tree.key = "/repo/.git".into();
                }
            }
            let input = crate::pull_request::workspace_input(
                &live.workspaces[0],
                &crate::pull_request::Origin::Local,
            )
            .unwrap();
            seed_merged(view, input);

            let probed = drawer_probe(view, 0, Ok(clean()));
            let candidate = probed.job.clone();
            let requested = view.request_cleanup_removal(probed).unwrap();
            assert_eq!(requested.workspace, "w1");
            assert_eq!(requested.boot_id, snapshot().boot_id);
            assert_eq!(&requested.item, candidate.item());
            assert!(removing(view).is_some_and(|sent| sent.workspace == "w1"));
            assert!(view.cleanup_removal_waiting());
            assert_eq!(view.cleanup_removal_answer(&requested), None);

            // With the automatic cleanup on, it waits for the answer: no
            // check of its own, and no second send.
            view.config.remove_merged_worktrees = true;
            view.update_merged_cleanup(window, cx);
            assert!(!probing(view));
            assert!(removing(view).is_some_and(|sent| sent.workspace == "w1"));
            requested
        })
    });
    server
        .stream
        .set_read_timeout(Some(Duration::from_millis(300)))
        .unwrap();
    let mut removals = Vec::new();
    while let Ok(message) = read_message(&mut server.stream, MAX_FRAME_SIZE) {
        if let ClientMessage::ClientShellEndpointRequest { request, .. } = message {
            let request: serde_json::Value = serde_json::from_str(&request).unwrap();
            if request["method"] == Method::WorktreeRemove.as_str() {
                removals.push(request);
            }
        }
    }
    let [removal] = &removals[..] else {
        panic!("{removals:?}");
    };
    assert_eq!(
        removal["params"],
        serde_json::json!({"workspace_id": "w1", "force": false, "trust_repository": false})
    );
}
