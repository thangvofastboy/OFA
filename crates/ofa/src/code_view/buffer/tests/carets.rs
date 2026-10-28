use super::*;

#[test]
fn typing_and_deleting_act_at_every_caret_as_one_step() {
    let mut buffer = at("a\nb\nc", 0);
    buffer.add_caret(2);
    buffer.add_caret(4);
    assert!(buffer.has_carets());
    buffer.at_each_caret(|buffer| buffer.insert("x"));
    assert_eq!(buffer.text(), "xa\nxb\nxc");
    buffer.at_each_caret(|buffer| buffer.delete_backward(false));
    assert_eq!(buffer.text(), "a\nb\nc");
    buffer.at_each_caret(|buffer| buffer.insert("-"));
    assert!(buffer.undo());
    assert_eq!(buffer.text(), "a\nb\nc");
    assert!(!buffer.has_carets(), "undo leaves one caret");
}

#[test]
fn the_next_match_and_the_line_below_get_carets() {
    let mut buffer = at("foo bar foo foo", 0);
    buffer.add_next_match();
    assert_eq!(buffer.selected(), "foo");
    buffer.add_next_match();
    buffer.add_next_match();
    assert_eq!(buffer.other_carets().count(), 2);
    buffer.at_each_caret(|buffer| buffer.insert("baz"));
    assert_eq!(buffer.text(), "baz bar baz baz");
    assert_eq!(buffer.selected_everywhere(), "");

    let mut buffer = at("abc\nabc\nabc", 1);
    buffer.add_caret_vertically(true);
    buffer.add_caret_vertically(true);
    buffer.at_each_caret(|buffer| buffer.insert("|"));
    assert_eq!(buffer.text(), "a|bc\na|bc\na|bc");
    // A second Alt-click on a caret takes it away.
    buffer.add_caret(2);
    assert_eq!(buffer.other_carets().count(), 1);
}
