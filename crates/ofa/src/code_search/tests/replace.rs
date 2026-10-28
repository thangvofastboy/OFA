//! Replace in Files from the picker's Text tab.
use super::everywhere::{opened, settle};
use super::*;

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| crate::sidebar::layout_tests::full_draw(window, cx).clear(cx));
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    draw(cx);
    let bounds = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(bounds.center(), gpui::Modifiers::default());
    cx.run_until_parked();
}

#[gpui::test]
fn replace_all_asks_then_rewrites_every_match(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = opened(&dir, Mode::Text, None, cx);
    cx.simulate_input("alpha");
    settle(cx);
    cx.simulate_keystrokes("alt-r");
    cx.simulate_input("omega");
    draw(cx);
    // The listed lines show what they will read.
    assert!(cx.debug_bounds("code-search-replace-row-0").is_some());
    click(cx, "code-search-replace-all");
    assert!(
        cx.debug_bounds("code-search-replace-confirm").is_some(),
        "it asks first"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("README.md")).unwrap(),
        "Alpha and beta\n"
    );
    click(cx, "code-search-replace-yes");
    settle(cx);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("README.md")).unwrap(),
        "omega and beta\n"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("src/lib.rs")).unwrap(),
        "pub fn omega() {}\n\npub struct Beta;\n"
    );
    view.read_with(cx, |view, _| {
        let (flash, _) = view.flash.as_ref().unwrap();
        assert!(flash.text.contains('2'), "{}", flash.text);
    });
    // The search runs again and finds nothing left.
    search(&view, cx, |code| assert!(code.lines.hits.is_empty()));
}

#[gpui::test]
fn alt_enter_replaces_only_the_selected_line(cx: &mut TestAppContext) {
    let dir = checkout();
    let (_view, cx) = opened(&dir, Mode::Text, None, cx);
    cx.simulate_input("alpha");
    settle(cx);
    cx.simulate_keystrokes("alt-r");
    cx.simulate_input("omega");
    cx.simulate_keystrokes("alt-enter");
    settle(cx);
    // The first listed line is the README's.
    assert_eq!(
        std::fs::read_to_string(dir.path().join("README.md")).unwrap(),
        "omega and beta\n"
    );
    assert!(
        std::fs::read_to_string(dir.path().join("src/lib.rs"))
            .unwrap()
            .contains("alpha")
    );
}

#[gpui::test]
fn a_file_with_unsaved_edits_is_left_alone(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = opened(&dir, Mode::Text, None, cx);
    let target = crate::editor::EditorTarget {
        path: dir.path().join("src/lib.rs"),
        line: Some(1),
    };
    cx.update(|window, cx| view.update(cx, |view, cx| view.open_code_view(&target, window, cx)));
    cx.run_until_parked();
    cx.update(|_, cx| {
        view.update(cx, |view, cx| {
            let editor = view.code_views.values().next().unwrap().editor.clone();
            editor.update(cx, |editor, cx| editor.insert_for_test("// edited\n", cx));
        })
    });
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.open_code_search(Mode::Text, window, cx))
    });
    cx.run_until_parked();
    cx.simulate_input("alpha");
    settle(cx);
    cx.simulate_keystrokes("alt-r");
    cx.simulate_input("omega");
    click(cx, "code-search-replace-all");
    click(cx, "code-search-replace-yes");
    settle(cx);
    assert!(
        std::fs::read_to_string(dir.path().join("src/lib.rs"))
            .unwrap()
            .contains("alpha")
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("README.md")).unwrap(),
        "omega and beta\n"
    );
}

#[gpui::test]
fn undo_puts_a_replace_all_back_even_after_the_picker_closed(cx: &mut TestAppContext) {
    let dir = checkout();
    let (view, cx) = opened(&dir, Mode::Text, None, cx);
    cx.simulate_input("alpha");
    settle(cx);
    cx.simulate_keystrokes("alt-r");
    cx.simulate_input("omega");
    click(cx, "code-search-replace-all");
    click(cx, "code-search-replace-yes");
    settle(cx);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("README.md")).unwrap(),
        "omega and beta\n"
    );
    // Closed and opened again, the undo is still there.
    cx.simulate_keystrokes("escape");
    cx.update(|window, cx| {
        view.update(cx, |view, cx| view.open_code_search(Mode::Text, window, cx))
    });
    cx.run_until_parked();
    click(cx, "code-search-replace-undo");
    settle(cx);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("README.md")).unwrap(),
        "Alpha and beta\n"
    );
    assert!(
        std::fs::read_to_string(dir.path().join("src/lib.rs"))
            .unwrap()
            .contains("alpha")
    );
    draw(cx);
    assert!(
        cx.debug_bounds("code-search-replace-undo").is_none(),
        "undone once"
    );
}

#[gpui::test]
fn line_replaces_undo_one_at_a_time_newest_first(cx: &mut TestAppContext) {
    let dir = checkout();
    let (_view, cx) = opened(&dir, Mode::Text, None, cx);
    cx.simulate_input("alpha");
    settle(cx);
    cx.simulate_keystrokes("alt-r");
    cx.simulate_input("omega");
    // The README's line, then lib.rs's, which is first once the README's
    // no longer matches.
    cx.simulate_keystrokes("alt-enter");
    settle(cx);
    cx.simulate_keystrokes("alt-enter");
    settle(cx);
    let read = |name: &str| std::fs::read_to_string(dir.path().join(name)).unwrap();
    assert_eq!(read("README.md"), "omega and beta\n");
    assert!(read("src/lib.rs").contains("omega"));
    draw(cx);
    assert!(cx.debug_bounds("code-search-replace-undo").is_some());
    click(cx, "code-search-replace-undo");
    settle(cx);
    assert!(read("src/lib.rs").contains("alpha"), "the newest first");
    assert_eq!(read("README.md"), "omega and beta\n");
    click(cx, "code-search-replace-undo");
    settle(cx);
    assert_eq!(read("README.md"), "Alpha and beta\n");
    draw(cx);
    assert!(
        cx.debug_bounds("code-search-replace-undo").is_none(),
        "nothing left to undo"
    );
}

#[gpui::test]
fn a_line_replace_takes_a_checkpoint_first(cx: &mut TestAppContext) {
    let dir = checkout();
    // A checkpoint needs a branch with a commit to hang from.
    std::fs::write(dir.path().join("README.md"), "Alpha and beta\n").unwrap();
    let git = |args: &[&str]| {
        let status = std::process::Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(dir.path())
            .status()
            .unwrap();
        assert!(status.success());
    };
    git(&["add", "-A"]);
    git(&["commit", "-q", "-m", "start"]);
    let (_view, cx) = opened(&dir, Mode::Text, None, cx);
    cx.simulate_input("alpha");
    settle(cx);
    cx.simulate_keystrokes("alt-r");
    cx.simulate_input("omega");
    cx.simulate_keystrokes("alt-enter");
    settle(cx);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("README.md")).unwrap(),
        "omega and beta\n"
    );
    let checkout = crate::checkpoint::local::checkout(dir.path()).unwrap();
    let saved =
        crate::checkpoint::direct::list(&checkout, crate::checkpoint::direct::here).unwrap();
    assert!(
        saved
            .iter()
            .any(|checkpoint| checkpoint.label == "Before replacing a line"),
        "{saved:?}"
    );
}
