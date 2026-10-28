//! The editor's Find and Go to Line bar.
use super::editing::{open, primary};
use super::*;

/// Whether the bar shows.
pub(super) fn bar_open(cx: &mut VisualTestContext) -> bool {
    draw(cx);
    cx.debug_bounds("code-find").is_some()
}

#[gpui::test]
fn find_steps_through_matches_and_escape_returns_to_the_text(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.rs");
    std::fs::write(&path, "let a = 1;\nlet b = A;\nlet c = a;\n").unwrap();
    let (_view, editor, cx) = open(&path, cx);
    cx.simulate_keystrokes(&primary("f"));
    assert!(bar_open(cx), "the bar opens");
    cx.simulate_input("a");
    cx.run_until_parked();
    let selected = |editor: &Entity<super::super::CodeEditor>, cx: &mut VisualTestContext| {
        editor.read_with(cx, |editor, _| editor.buffer.selection())
    };
    // `let a`, `A` and `a` match, case aside; the caret was at the top.
    assert_eq!(selected(&editor, cx), 4..5);
    cx.simulate_keystrokes("enter");
    assert_eq!(selected(&editor, cx), 19..20);
    cx.simulate_keystrokes("enter enter");
    assert_eq!(selected(&editor, cx), 4..5, "round to the first");
    cx.simulate_keystrokes("shift-enter");
    assert_eq!(selected(&editor, cx), 30..31);
    // Typing goes to the field, not the file.
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.text(), "let a = 1;\nlet b = A;\nlet c = a;\n");
    });
    cx.simulate_keystrokes("escape");
    assert!(!bar_open(cx), "the bar closes");
    cx.simulate_input("x");
    editor.read_with(cx, |editor, _| {
        assert!(editor.text().contains("let c = x;"))
    });
}

#[gpui::test]
fn go_to_line_moves_the_caret(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.rs");
    let source: String = (1..=30).map(|i| format!("fn f{i}() {{}}\n")).collect();
    std::fs::write(&path, source).unwrap();
    let (_view, editor, cx) = open(&path, cx);
    cx.simulate_keystrokes("ctrl-g");
    cx.simulate_input("12");
    cx.simulate_keystrokes("enter");
    assert!(!bar_open(cx));
    editor.read_with(cx, |editor, _| assert_eq!(editor.caret_line(), 12));
}
