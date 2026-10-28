//! A code tab's status bar: where the caret is and what is selected, the
//! file's indentation and language, and its wrap and Go to Line controls.
use super::editing::open;
use super::find::bar_open;
use super::*;

#[gpui::test]
fn the_status_bar_follows_the_caret_and_switches_wrap(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.rs");
    std::fs::write(&path, "fn main() {\n    one();\n}\n").unwrap();
    let (_view, editor, cx) = open(&path, cx);
    cx.run_until_parked();
    draw(cx);
    assert!(cx.debug_bounds("code-status-bar").is_some());
    cx.simulate_keystrokes("down right right");
    editor.read_with(cx, |editor, _| {
        let status = editor.status();
        assert_eq!((status.line, status.column), (2, 3));
        assert_eq!(status.indent, (4, true));
        assert!(!status.crlf);
        assert_eq!(status.language, Some("Rust"));
        assert!(!status.wrap);
    });
    cx.simulate_keystrokes("shift-right shift-right");
    editor.read_with(cx, |editor, _| assert_eq!(editor.status().selected, 2));

    draw(cx);
    let wrap = cx.debug_bounds("code-status-wrap").unwrap();
    cx.simulate_click(wrap.center(), gpui::Modifiers::default());
    editor.read_with(cx, |editor, _| assert!(editor.status().wrap));

    draw(cx);
    let position = cx.debug_bounds("code-status-position").unwrap();
    cx.simulate_click(position.center(), gpui::Modifiers::default());
    assert!(bar_open(cx), "the position opens Go to Line");
}
