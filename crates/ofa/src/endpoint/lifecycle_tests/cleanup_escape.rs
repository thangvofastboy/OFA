use super::*;

/// The Clean up drawer beside a pane takes Escape only while it has the
/// keyboard: with the pane focused, Escape goes to the pane, as it does for
/// an agent or vim, and the drawer stays open.
#[gpui::test]
fn escape_with_the_pane_focused_goes_to_the_pane_not_the_drawer(cx: &mut gpui::TestAppContext) {
    let (fixture, cx) = cx.add_window_view(|window, cx| {
        Fixture(cx.new(|cx| crate::sidebar::layout_tests::fixture_window(window, cx)))
    });
    let view = fixture.update(cx, |fixture, _| fixture.0.clone());
    let (endpoint, mut server) = connected_endpoint("cleanup-escape");
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            prepare_mouse(view, endpoint, cx);
            view.live.activation = Some(crate::state::SurfaceActivation {
                request: "activate-1".into(),
                boot: view.live.snapshot.as_ref().unwrap().boot_id.clone(),
                revision: Some(view.live.surface.as_ref().unwrap().projection_revision),
                failed: false,
                focus: None,
                active: true,
            });
            view.show_cleanup_failed(window, cx);
            window.focus(&view.focus, cx);
        });
    });
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));

    // Through the window's own dispatch the drawer lets Escape pass...
    cx.simulate_keystrokes("escape");
    // ...and the window's key handler, which a test fixture's root does not
    // forward to, sends it to the pane.
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let event = gpui::KeyDownEvent {
                keystroke: crate::host_keys::parse("escape").unwrap(),
                is_held: false,
                prefer_character_input: false,
            };
            view.key_down(&event, window, cx);
        })
    });
    view.update(cx, |view, cx| {
        assert!(view.cleanup_drawer.is_some());
        view.send(ClientPaneInputEvent::TextCommit("sentinel".into()), cx);
    });
    let ClientMessage::ClientShellPaneInput { events, .. } = server.receive() else {
        panic!("not pane input");
    };
    assert_ne!(
        events,
        vec![ClientPaneInputEvent::TextCommit("sentinel".into())],
        "Escape never reached the pane"
    );
}
