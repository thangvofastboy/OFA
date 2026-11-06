//! Editing a file in a code tab: typing through the input method, saving,
//! undoing, and a file another program changes.
use super::*;
use gpui::EntityInputHandler as _;
use std::time::Duration;

/// The platform's shortcut for `key`: Cmd on macOS, Ctrl elsewhere.
pub(super) fn primary(key: &str) -> String {
    if cfg!(target_os = "macos") {
        format!("cmd-{key}")
    } else {
        format!("ctrl-{key}")
    }
}

pub(super) fn open<'a>(
    path: &std::path::Path,
    cx: &'a mut TestAppContext,
) -> (
    Entity<HerdrWindow>,
    Entity<super::super::CodeEditor>,
    &'a mut VisualTestContext,
) {
    let (view, cx) = window(cx);
    let target = EditorTarget {
        path: path.to_owned(),
        line: Some(1),
    };
    cx.update(|window, cx| view.update(cx, |view, cx| view.open_code_view(&target, window, cx)));
    cx.run_until_parked();
    draw(cx);
    let editor = view.read_with(cx, |view, _| {
        view.code_views.values().next().unwrap().editor.clone()
    });
    (view, editor, cx)
}

#[gpui::test]
fn typing_saving_and_undoing_in_a_code_tab(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.rs");
    std::fs::write(&path, "fn main() {\n}\n").unwrap();
    let (_view, editor, cx) = open(&path, cx);
    cx.simulate_keystrokes("end enter tab");
    cx.simulate_input("println!(\"xin ch\u{e0}o\");");
    cx.run_until_parked();
    let text = "fn main() {\n    println!(\"xin ch\u{e0}o\");\n}\n";
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.text(), text);
        assert!(editor.is_dirty());
    });
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "fn main() {\n}\n");
    cx.simulate_keystrokes(&primary("s"));
    cx.run_until_parked();
    assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    editor.read_with(cx, |editor, _| assert!(!editor.is_dirty()));
    // Undo takes back the typed words, then the indentation and the break.
    cx.simulate_keystrokes(&primary("z"));
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.text(), "fn main() {\n    \n}\n");
        assert!(editor.is_dirty());
    });
    cx.simulate_keystrokes(&format!("{} {}", primary("z"), primary("z")));
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.text(), "fn main() {\n}\n")
    });
}

#[gpui::test]
fn the_input_method_composes_in_place(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.md");
    std::fs::write(&path, "").unwrap();
    let (_view, editor, cx) = open(&path, cx);
    // Telex composing "Việt" one keystroke at a time, then committing it.
    cx.update(|window, cx| {
        editor.update(cx, |editor, cx| {
            for step in ["V", "Vi", "Vie", "Vi\u{ea}", "Vi\u{1ec7}", "Vi\u{1ec7}t"] {
                editor.replace_and_mark_text_in_range(None, step, None, window, cx);
                assert!(editor.marked_text_range(window, cx).is_some());
            }
            editor.replace_text_in_range(None, "Vi\u{1ec7}t", window, cx);
            assert!(editor.marked_text_range(window, cx).is_none());
        })
    });
    editor.read_with(cx, |editor, _| assert_eq!(editor.text(), "Vi\u{1ec7}t"));
}

#[gpui::test]
fn a_file_changed_elsewhere_is_taken_unless_unsaved(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("lib.rs");
    std::fs::write(&path, "a\n").unwrap();
    let (_view, editor, cx) = open(&path, cx);
    // An agent rewrites the file: nothing is unsaved, so it shows at once.
    std::fs::write(&path, "agent wrote this\n").unwrap();
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.text(), "agent wrote this\n");
        assert!(!editor.conflict);
    });
    // With unsaved typing, a change is reported and the typing kept.
    cx.simulate_input("mine ");
    std::fs::write(&path, "the agent again, longer\n").unwrap();
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    editor.read_with(cx, |editor, _| {
        assert!(editor.conflict);
        assert!(editor.text().starts_with("mine "));
    });
    cx.update(|_, cx| editor.update(cx, |editor, cx| editor.reload(cx)));
    cx.run_until_parked();
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.text(), "the agent again, longer\n");
        assert!(!editor.conflict && !editor.is_dirty());
    });
}

/// A file deleted under an open, clean tab is reported, so Save does not
/// quietly bring it back.
#[gpui::test]
fn a_file_deleted_elsewhere_is_reported(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("gone.rs");
    std::fs::write(&path, "a\n").unwrap();
    let (_view, editor, cx) = open(&path, cx);
    std::fs::remove_file(&path).unwrap();
    cx.executor().advance_clock(Duration::from_secs(3));
    cx.run_until_parked();
    editor.read_with(cx, |editor, _| {
        assert!(editor.conflict);
        assert_eq!(editor.text(), "a\n");
    });
}

#[gpui::test]
fn closing_a_tab_with_unsaved_changes_asks_once(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("draft.rs");
    std::fs::write(&path, "").unwrap();
    let (view, _editor, cx) = open(&path, cx);
    let id = view.read_with(cx, |view, _| *view.code_views.keys().next().unwrap());
    cx.simulate_input("unsaved");
    draw(cx);
    view.read_with(cx, |view, cx| assert!(view.code_unsaved(id, cx)));
    let close = |cx: &mut VisualTestContext| {
        cx.update(|window, cx| view.update(cx, |view, cx| view.close_browser_tab(id, window, cx)));
    };
    close(cx);
    view.read_with(cx, |view, cx| {
        assert!(cx.global::<Store>().get(id).is_some(), "kept");
        assert!(view.flash.is_some());
    });
    close(cx);
    view.read_with(cx, |_, cx| {
        assert!(
            cx.global::<Store>().get(id).is_none(),
            "discarded on the second close"
        );
    });
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "");
}
