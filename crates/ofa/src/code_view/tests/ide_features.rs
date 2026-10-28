//! The editor's IDE features as a user reaches them: brackets typed in
//! pairs, more carets, folding, wrapping, zoom, breadcrumbs, previews,
//! breakpoints, and going back to where a jump started.
use super::editing::{open, primary};
use super::*;

#[gpui::test]
fn brackets_pair_and_carets_type_together(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.rs");
    std::fs::write(&path, "let a = 1;\nlet a = 2;\n").unwrap();
    let (_view, editor, cx) = open(&path, cx);
    cx.simulate_keystrokes("end");
    cx.simulate_input("(");
    editor.read_with(cx, |editor, _| {
        assert!(editor.text().starts_with("let a = 1;()"))
    });
    cx.simulate_input(")");
    editor.read_with(cx, |editor, _| {
        assert!(editor.text().starts_with("let a = 1;()\n"))
    });
    cx.simulate_keystrokes(&primary("z"));
    cx.simulate_keystrokes(&primary("z"));
    // Cmd-D or Ctrl-D selects `a`, then its next match; typing renames both.
    cx.update(|_, cx| editor.update(cx, |editor, cx| editor.go_to(1, cx)));
    cx.simulate_keystrokes("right right right right");
    cx.simulate_keystrokes(&primary("d"));
    cx.simulate_keystrokes(&primary("d"));
    cx.simulate_input("b");
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.text(), "let b = 1;\nlet b = 2;\n")
    });
}

#[gpui::test]
fn blocks_fold_lines_wrap_and_the_text_zooms(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.rs");
    let long = "word ".repeat(60);
    std::fs::write(
        &path,
        format!("fn main() {{\n    one();\n    two();\n}}\n// {long}\n"),
    )
    .unwrap();
    let (view, editor, cx) = open(&path, cx);
    draw(cx);
    let rows = |cx: &mut VisualTestContext| editor.read_with(cx, |editor, _| editor.drawn_rows());
    let before = rows(cx);
    let fold = if cfg!(target_os = "macos") {
        "cmd-alt-["
    } else {
        "ctrl-shift-["
    };
    cx.simulate_keystrokes(fold);
    draw(cx);
    assert_eq!(rows(cx), before - 2, "the block's two lines fold away");
    let unfold = if cfg!(target_os = "macos") {
        "cmd-alt-]"
    } else {
        "ctrl-shift-]"
    };
    cx.simulate_keystrokes(unfold);
    draw(cx);
    assert_eq!(rows(cx), before);
    cx.simulate_keystrokes("alt-z");
    draw(cx);
    assert!(rows(cx) > before, "the long comment wraps");
    let size = |cx: &mut VisualTestContext| editor.read_with(cx, |editor, _| editor.font_size());
    let set = size(cx);
    cx.simulate_keystrokes(&primary("="));
    assert_eq!(size(cx), set + 1.);
    cx.simulate_keystrokes(&primary("0"));
    assert_eq!(size(cx), set);
    // The caret inside `main` names it in the breadcrumbs.
    cx.update(|_, cx| editor.update(cx, |editor, cx| editor.go_to(2, cx)));
    cx.run_until_parked();
    draw(cx);
    assert!(cx.debug_bounds("code-breadcrumbs").is_some());
    drop(view);
}

#[gpui::test]
fn markdown_and_images_preview(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("README.md");
    std::fs::write(&path, "# Title\n\nSome *text*.\n").unwrap();
    let (view, _editor, cx) = open(&path, cx);
    let toggle = cx.debug_bounds("code-markdown-toggle").unwrap();
    cx.simulate_click(toggle.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    draw(cx);
    assert!(cx.debug_bounds("code-markdown").is_some());
    view.read_with(cx, |view, _| {
        let lines = view
            .code_views
            .values()
            .next()
            .unwrap()
            .markdown_lines()
            .unwrap();
        assert!(lines.iter().any(|line| line.text.contains("Title")));
    });
    assert!(super::super::preview::is_image(std::path::Path::new(
        "/a/b.PNG"
    )));
    assert!(!super::super::preview::is_image(std::path::Path::new(
        "/a/b.rs"
    )));
}

#[gpui::test]
fn a_click_on_a_line_number_sets_a_breakpoint(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("main.py");
    std::fs::write(&path, "x = 1\ny = 2\n").unwrap();
    let (view, editor, cx) = open(&path, cx);
    draw(cx);
    let code = cx.debug_bounds("code-editor").unwrap();
    let number = editor
        .read_with(cx, |editor, _| editor.number_zone_x())
        .unwrap();
    let second = gpui::point(
        number,
        code.top() + gpui::px(editor.read_with(cx, |editor, _| editor.row_height()) * 1.5),
    );
    cx.simulate_click(second, gpui::Modifiers::default());
    cx.update(|window, cx| view.update(cx, |view, cx| view.answer_editor_asks(window, cx)));
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.breakpoints(), &[2].into())
    });
    view.read_with(cx, |view, _| {
        assert_eq!(view.ide.debugger.lines_of(&path), [2].into())
    });
}

#[gpui::test]
fn back_returns_to_where_a_jump_started(cx: &mut TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let first = dir.path().join("a.rs");
    let second = dir.path().join("b.rs");
    std::fs::write(&first, "a\n").unwrap();
    std::fs::write(&second, "b\n").unwrap();
    let (view, _editor, cx) = open(&first, cx);
    let target = EditorTarget {
        path: second.clone(),
        line: Some(1),
    };
    cx.update(|window, cx| view.update(cx, |view, cx| view.jump_to(&target, window, cx)));
    cx.run_until_parked();
    cx.update(|window, cx| view.update(cx, |view, cx| view.navigate_code(true, window, cx)));
    cx.run_until_parked();
    view.read_with(cx, |view, _| {
        let recent: Vec<_> = view.ide.history.recent().cloned().collect();
        assert_eq!(recent[0], first, "back reopened the first file");
    });
}
