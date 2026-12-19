use super::*;

/// A setup for a checkout the user has moved away from opens its tab
/// without taking focus, and the window stays where the user is.
#[gpui::test]
fn a_setup_that_does_not_follow_leaves_focus_alone(cx: &mut gpui::TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    write_scripts(dir.path(), "[scripts]\nsetup = \"npm ci\"\n");
    let mut peer = MockPeer::advertising(&["worktree.list", "tab.create"]);
    let (view, cx) = cx.add_window_view(fixture_window);
    let config = config::read(
        &herdr_client::ConnectTarget::Local,
        dir.path().to_str().unwrap(),
        &AtomicBool::new(false),
    )
    .unwrap()
    .unwrap();
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            connect(view, &peer, cx);
            let setup = Launch {
                follow: false,
                ..launch(view, ScriptKind::Setup, Some(dir.path()))
            };
            cx.default_global::<Trust>().grant(setup.grant(&config));
            view.start_worktree_script(setup, cx).unwrap();
        })
    });
    cx.run_until_parked();
    let tab = peer.request();
    assert_eq!(tab["method"], "tab.create");
    assert_eq!(tab["params"]["focus"], false);
    let id = tab["id"].as_str().unwrap();
    peer.respond("boot-v1", id, &answer(id, tab_created()));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.pending_navigation = None;
            view.live.script_response = Some((id.into(), Some(Ok(tab_created()))));
            view.poll_worktree_script(window, cx);
            assert_eq!(step(view), "none");
            assert!(view.pending_navigation.is_none());
        })
    });
}
