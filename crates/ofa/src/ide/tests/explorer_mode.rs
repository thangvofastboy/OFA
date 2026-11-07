//! The explorer: IDE mode's tree and right-click menu in the sidebar's
//! place, with the terminal's groups left as they are.
use super::*;

fn explorer(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.command(Command::ToggleExplorer, window, cx)
        })
    });
    cx.run_until_parked();
    draw(cx);
}

#[gpui::test]
fn the_explorer_lists_the_checkout_without_the_editor_layout(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = window(cx, &dir.path().join("src"));
    draw(cx);
    explorer(&view, cx);
    view.read_with(cx, |view, _| {
        assert!(view.tree_shown());
        assert!(!view.ide_on());
        assert!(!view.is_split(), "the terminal keeps its one group");
        assert!(view.ide_editor_group().is_none());
    });
    assert!(cx.debug_bounds("ide-tree").is_some());
    assert!(
        cx.debug_bounds("ide-terminal-side").is_none(),
        "an IDE-only button"
    );
    assert_eq!(listed(&view, cx), ["src", "README.md"]);

    explorer(&view, cx);
    view.read_with(cx, |view, _| {
        assert!(!view.tree_shown());
        assert!(view.ide.refresh.is_none(), "nothing reads a hidden tree");
    });
    assert!(cx.debug_bounds("ide-tree").is_none());
}

#[gpui::test]
fn leaving_ide_mode_keeps_an_open_explorer(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = window(cx, dir.path());
    explorer(&view, cx);
    toggle(&view, cx);
    toggle(&view, cx);
    view.read_with(cx, |view, _| {
        assert!(!view.ide_on());
        assert!(view.tree_shown());
        assert!(
            view.ide.refresh.is_some(),
            "the explorer still follows changes"
        );
    });
    assert!(cx.debug_bounds("ide-tree").is_some());
}

#[gpui::test]
fn the_explorer_menu_copies_a_path(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = window(cx, dir.path());
    explorer(&view, cx);
    let at = gpui::point(gpui::px(20.), gpui::px(80.));
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.open_tree_menu("README.md".into(), false, at, cx);
        })
    });
    draw(cx);
    let item = cx.debug_bounds("ide-menu-copy-relative-path").unwrap();
    cx.simulate_click(item.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    let copied = cx.update(|_, cx| cx.read_from_clipboard().and_then(|item| item.text()));
    assert_eq!(copied.as_deref(), Some("README.md"));
    view.read_with(cx, |view, _| assert!(view.ide.menu.is_none()));
}

#[gpui::test]
fn the_menu_offers_the_trash_before_a_permanent_delete(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = window(cx, dir.path());
    explorer(&view, cx);
    let at = gpui::point(gpui::px(20.), gpui::px(80.));
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.open_tree_menu("README.md".into(), false, at, cx);
        })
    });
    draw(cx);
    let trash = cx.debug_bounds("ide-menu-trash").unwrap();
    let delete = cx.debug_bounds("ide-menu-delete").unwrap();
    assert!(trash.top() < delete.top());
    // Deleting for good still asks first.
    cx.simulate_click(delete.center(), gpui::Modifiers::default());
    draw(cx);
    assert!(cx.debug_bounds("ide-delete-confirm").is_some());
    assert!(dir.path().join("README.md").exists());
}

#[gpui::test]
fn the_tree_and_a_code_tab_ask_the_helper_about_a_file(cx: &mut TestAppContext) {
    use crate::window::explain::Card;
    let dir = checkout();
    let (view, cx) = window(cx, dir.path());
    explorer(&view, cx);
    let at = gpui::point(gpui::px(20.), gpui::px(80.));
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            view.open_tree_menu("README.md".into(), false, at, cx);
        })
    });
    draw(cx);
    let item = cx.debug_bounds("ide-menu-explain").unwrap();
    cx.simulate_click(item.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        assert_eq!(view.explain.card, Some(Card::Ask("# hi\n".into())));
    });

    // A code tab sends its whole file when nothing is selected.
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            view.explain.card = None;
            view.open_from_tree("src/lib.rs", window, cx);
        })
    });
    cx.run_until_parked();
    draw(cx);
    let button = cx.debug_bounds("code-explain").unwrap();
    cx.simulate_click(button.center(), gpui::Modifiers::default());
    view.read_with(cx, |view, _| {
        assert_eq!(
            view.explain.card,
            Some(Card::Ask("pub fn alpha() {}\n".into()))
        );
    });
}

#[gpui::test]
fn deleting_a_file_closes_its_code_tab(cx: &mut TestAppContext) {
    use super::super::naming::Ask;
    let dir = checkout();
    let (view, cx) = window(cx, dir.path());
    explorer(&view, cx);
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.open_from_tree("README.md", window, cx))
    });
    cx.run_until_parked();
    view.read_with(cx, |view, _| assert_eq!(view.code_views.len(), 1));
    cx.update(|window, cx| {
        view.update(cx, |view, cx| {
            let ask = Ask::Delete {
                path: "README.md".into(),
                folder: false,
            };
            view.begin_naming(ask, window, cx);
            view.commit_naming(window, cx);
        })
    });
    cx.run_until_parked();
    assert!(!dir.path().join("README.md").exists());
    // Views of closed tabs go on the window's next tick.
    cx.update(|_, cx| view.update(cx, |view, cx| view.poll_code_views(cx)));
    view.read_with(cx, |view, _| assert!(view.code_views.is_empty()));
}
