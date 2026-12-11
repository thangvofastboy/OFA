use super::*;

/// The name field is one click away from the branch the dialog opens on, and
/// its keys never reach the branch draft, which only takes the branch proposed
/// for the name.
#[gpui::test]
fn the_name_field_keeps_its_keys(cx: &mut gpui::TestAppContext) {
    let (view, cx) = cx.add_window_view(sidebar::layout_tests::fixture_window);
    cx.simulate_resize(gpui::size(gpui::px(900.), gpui::px(700.)));
    open_dialog(&view, cx, false, Tab::New);
    let name = |cx: &mut VisualTestContext| {
        cx.update(|_, cx| {
            let source = view.read(cx).menu.worktree.as_ref().unwrap();
            source.name.read(cx).text().to_owned()
        })
    };
    assert!(!cx.update(|window, cx| view.read(cx).worktree_name_focused(window, cx)));
    // Empty means the daemon's default label.
    assert_eq!(cx.update(|_, cx| view.read(cx).worktree_name(cx)), None);
    click_name(cx);
    assert!(cx.update(|window, cx| view.read(cx).worktree_name_focused(window, cx)));

    cx.simulate_input("Login work");
    cx.simulate_keystrokes("backspace left right");
    assert_eq!(name(cx), "Login wor");
    assert_eq!(
        cx.update(|_, cx| view.read(cx).worktree_name(cx)),
        Some("Login wor".into())
    );
    // A key that reached the draft would have edited or deselected it.
    cx.update(|_, cx| {
        let input = view.read(cx).menu.input.as_ref().unwrap();
        assert_eq!(input.text, "worktree/login-wor");
        assert_eq!(input.selection, 0..input.text.len());
    });

    // Clicking the branch field moves typing there, leaving the name alone.
    let field = cx.debug_bounds("dialog-input").unwrap();
    cx.simulate_click(field.center(), gpui::Modifiers::none());
    assert!(!cx.update(|window, cx| view.read(cx).worktree_name_focused(window, cx)));
    cx.simulate_keystrokes("cmd-a");
    cx.simulate_input("feature/login");
    assert_eq!(
        cx.update(|_, cx| view.read(cx).menu.input.as_ref().unwrap().text.clone()),
        "feature/login"
    );
    assert_eq!(name(cx), "Login wor");

    // A second click puts typing back on the name.
    click_name(cx);
    assert!(cx.update(|window, cx| view.read(cx).worktree_name_focused(window, cx)));

    // Enter from the name field submits the form; the fixture has no daemon.
    cx.simulate_keystrokes("enter");
    cx.update(|_, cx| {
        let view = view.read(cx);
        assert_eq!(
            view.menu.page,
            Some(Page::Dialog(WorkspaceAction::NewWorktree))
        );
        assert!(view.menu.error.is_some());
    });
    // Escape still dismisses from the name field.
    cx.simulate_keystrokes("escape");
    cx.update(|_, cx| assert!(view.read(cx).menu.page.is_none()));
}

/// A typed name rides along on `worktree.create` as its label, so the daemon
/// names the workspace as it creates it, on the branch proposed for that name;
/// an empty one leaves the label out and the first proposal in place.
#[gpui::test]
fn a_typed_name_labels_the_created_worktree(cx: &mut gpui::TestAppContext) {
    use serde_json::json;
    let mut daemon = on_daemon(cx);
    let view = daemon.view.clone();
    for name in ["  Login work ", "   "] {
        let proposal = daemon.cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.menu.reset();
                view.open_workspace_menu("w3", Default::default(), window, cx);
                view.open_workspace_dialog(WorkspaceAction::NewWorktree, window, cx);
                let source = view.menu.worktree.as_ref().unwrap();
                source
                    .name
                    .update(cx, |input, cx| input.set_text_selected(name, cx));
                view.menu.input.as_ref().unwrap().text.clone()
            })
        });
        // Submitted in its own update, as Enter is, so the branch has
        // already taken the name's proposal.
        let branch = daemon.cx.update(|window, cx| {
            view.update(cx, |view, cx| {
                // The last round's creation still waits; only its request matters here.
                view.creations = Default::default();
                // Read before submitting: Create closes the form at once.
                let branch = view.menu.input.as_ref().unwrap().text.clone();
                view.submit_workspace_dialog(window, cx);
                assert!(view.menu.error.is_none(), "{:?}", view.menu.error);
                branch
            })
        });
        if name.trim().is_empty() {
            assert_eq!(branch, proposal);
        } else {
            assert_eq!(branch, "worktree/login-work");
        }
        let request = daemon.created_request();
        let mut params = json!({"workspace_id": "w3", "base": "HEAD", "focus": false,
            "trust_repository": false, "branch": branch});
        if !name.trim().is_empty() {
            params["label"] = json!("Login work");
        }
        assert_eq!(request["params"], params);
    }
    daemon.client.handle.disconnect();
}
