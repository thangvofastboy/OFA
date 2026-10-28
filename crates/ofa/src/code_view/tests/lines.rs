//! Line commands bound to keys in a code tab.
use super::editing::{open, primary};
use super::*;

#[gpui::test]
fn line_commands_follow_their_keys(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.rs");
    std::fs::write(&path, "one();\ntwo();\n").unwrap();
    let (_view, editor, cx) = open(&path, cx);
    let text =
        |cx: &mut VisualTestContext| editor.read_with(cx, |editor, _| editor.text().to_owned());
    cx.simulate_keystrokes(&primary("/"));
    assert_eq!(text(cx), "// one();\ntwo();\n");
    cx.simulate_keystrokes(&primary("/"));
    assert_eq!(text(cx), "one();\ntwo();\n");
    cx.simulate_keystrokes("alt-down");
    assert_eq!(text(cx), "two();\none();\n");
    cx.simulate_keystrokes("alt-shift-up");
    assert_eq!(text(cx), "two();\none();\none();\n");
    cx.simulate_keystrokes(&primary("shift-k"));
    assert_eq!(text(cx), "two();\none();\n");
}

#[gpui::test]
fn a_file_without_line_comments_is_left_alone(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("page.html");
    std::fs::write(&path, "<p>hi</p>\n").unwrap();
    let (_view, editor, cx) = open(&path, cx);
    cx.simulate_keystrokes(&primary("/"));
    editor.read_with(cx, |editor, _| assert_eq!(editor.text(), "<p>hi</p>\n"));
}
