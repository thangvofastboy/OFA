//! The gutter's change marks follow edits, and a hunk reverts.
use super::editing::open;
use super::*;

#[gpui::test]
fn edits_mark_the_gutter_and_a_hunk_reverts(cx: &mut TestAppContext) {
    let directory = crate::code_view::blame::tests::repository();
    let path = directory.path().join("lib.rs");
    // The repository's file holds an uncommitted third line already.
    let (_view, editor, cx) = open(&path, cx);
    cx.run_until_parked();
    let hunks = editor.read_with(cx, |editor, _| editor.change_hunks());
    assert_eq!(hunks.len(), 1);
    assert!(hunks[0].old.is_empty(), "the third line was added");
    cx.update(|_, cx| editor.update(cx, |editor, cx| editor.revert_hunk(0, cx)));
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(400));
    cx.run_until_parked();
    editor.read_with(cx, |editor, _| {
        assert_eq!(editor.text(), "one\ntwo\n");
        assert!(editor.change_hunks().is_empty());
    });
}
