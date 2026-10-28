//! Blame in a code tab: the header turns it on, the gutter shows it while
//! the text is the file's, and a click asks for the line's commit.
use super::editing::open;
use super::*;

#[gpui::test]
fn blame_shows_while_the_text_is_the_files(cx: &mut TestAppContext) {
    let directory = crate::code_view::blame::tests::repository();
    let path = directory.path().join("lib.rs");
    let (view, editor, cx) = open(&path, cx);
    let toggle = |cx: &mut VisualTestContext| {
        let button = cx.debug_bounds("code-blame-toggle").unwrap();
        cx.simulate_click(button.center(), gpui::Modifiers::default());
    };
    toggle(cx);
    cx.run_until_parked();
    draw(cx);
    editor.read_with(cx, |editor, _| {
        assert!(editor.blame_on());
        let blame = editor.shown_blame().unwrap();
        assert_eq!(blame.line(1).unwrap().summary, "second");
    });
    assert!(cx.debug_bounds("code-blame").is_some());

    // A click on an annotation asks the window for its commit; the next
    // tick takes the ask, and this fixture has no checkout to review.
    let id = view.read_with(cx, |view, _| *view.code_views.keys().next().unwrap());
    let code = cx.debug_bounds("code-editor").unwrap();
    let annotation = gpui::point(code.left() + gpui::px(4.), code.top() + gpui::px(4.));
    cx.simulate_click(annotation, gpui::Modifiers::default());
    view.read_with(cx, |view, _| assert!(view.code_views[&id].blamed.is_some()));
    cx.update(|window, cx| view.update(cx, |view, cx| view.open_blamed_commits(window, cx)));
    view.read_with(cx, |view, _| assert!(view.code_views[&id].blamed.is_none()));

    // Edited text has no blame until it is saved.
    cx.simulate_input("x");
    editor.read_with(cx, |editor, _| assert!(editor.shown_blame().is_none()));

    toggle(cx);
    draw(cx);
    editor.read_with(cx, |editor, _| assert!(!editor.blame_on()));
    assert!(cx.debug_bounds("code-blame").is_none());
}

#[gpui::test]
fn inline_blame_follows_the_caret_and_its_setting(cx: &mut TestAppContext) {
    let directory = crate::code_view::blame::tests::repository();
    let (view, editor, cx) = open(&directory.path().join("lib.rs"), cx);
    cx.run_until_parked();
    draw(cx);
    let inline =
        |cx: &mut VisualTestContext| editor.read_with(cx, |editor, _| editor.inline_blame());
    // On by default, without the gutter's blame.
    editor.read_with(cx, |editor, _| assert!(!editor.blame_on()));
    let first = inline(cx).unwrap();
    assert!(first.starts_with("Ann, "), "{first}");
    assert!(first.ends_with(" \u{b7} first"), "{first}");

    cx.simulate_keystrokes("down");
    assert!(inline(cx).unwrap().ends_with(" \u{b7} second"));
    cx.simulate_keystrokes("down");
    assert_eq!(inline(cx).unwrap(), "Not committed yet");

    cx.simulate_input("x");
    assert_eq!(inline(cx), None, "edited text has no blame");

    cx.update(|_, cx| view.update(cx, |view, _| view.config.code.inline_blame = false));
    draw(cx);
    assert_eq!(inline(cx), None);
}

#[gpui::test]
fn resting_on_blame_shows_its_commit(cx: &mut TestAppContext) {
    let directory = crate::code_view::blame::tests::repository();
    let (_view, editor, cx) = open(&directory.path().join("lib.rs"), cx);
    cx.run_until_parked();
    draw(cx);
    // The gutter's blame of the first line, then a rest on it.
    let button = cx.debug_bounds("code-blame-toggle").unwrap();
    cx.simulate_click(button.center(), gpui::Modifiers::default());
    cx.run_until_parked();
    draw(cx);
    let code = cx.debug_bounds("code-editor").unwrap();
    let annotation = gpui::point(code.left() + gpui::px(6.), code.top() + gpui::px(4.));
    cx.simulate_mouse_move(annotation, None, gpui::Modifiers::default());
    draw(cx);
    assert!(
        cx.debug_bounds("code-blame-hover").is_none(),
        "waits a moment"
    );
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(400));
    cx.run_until_parked();
    draw(cx);
    assert!(cx.debug_bounds("code-blame-hover").is_some());
    assert!(cx.debug_bounds("code-blame-hover-message").is_some());
    editor.read_with(cx, |editor, _| {
        let (mail, message) = editor.hovered_commit().unwrap();
        assert_eq!(mail, "a@example.invalid");
        assert_eq!(message.as_deref(), Some("first"));
    });

    // Moving onto the text ends it.
    let text = gpui::point(code.right() - gpui::px(10.), code.top() + gpui::px(4.));
    cx.simulate_mouse_move(text, None, gpui::Modifiers::default());
    draw(cx);
    assert!(cx.debug_bounds("code-blame-hover").is_none());
}
