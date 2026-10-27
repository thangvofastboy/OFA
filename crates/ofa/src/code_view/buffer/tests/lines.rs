//! Commands on whole lines, and finding text.
use super::*;

/// A buffer over `text` with `selection` selected.
fn selecting(text: &str, selection: Range<usize>) -> Buffer {
    let mut buffer = Buffer::new(text);
    buffer.select_to(selection.start, false);
    buffer.select_to(selection.end, true);
    buffer
}

#[test]
fn comments_go_at_the_shallowest_indent_and_come_back_out() {
    let mut buffer = selecting("fn a() {\n    one();\n\n        two();\n}", 9..30);
    buffer.toggle_comment("//");
    assert_eq!(
        buffer.text(),
        "fn a() {\n    // one();\n\n    //     two();\n}",
        "blank lines are left alone"
    );
    buffer.toggle_comment("//");
    assert_eq!(buffer.text(), "fn a() {\n    one();\n\n        two();\n}");
    assert!(buffer.undo());
    assert_eq!(
        buffer.text(),
        "fn a() {\n    // one();\n\n    //     two();\n}"
    );
}

#[test]
fn a_mixed_block_is_commented_rather_than_uncommented() {
    let mut buffer = selecting("# a\nb", 0..5);
    buffer.toggle_comment("#");
    assert_eq!(buffer.text(), "# # a\n# b");
}

#[test]
fn lines_move_past_their_neighbours_and_stop_at_the_ends() {
    let mut buffer = at("one\ntwo\nthree", 5);
    assert!(buffer.move_lines(true));
    assert_eq!(buffer.text(), "two\none\nthree");
    assert_eq!(buffer.selected(), "two");
    assert!(!buffer.move_lines(true), "already first");
    assert!(buffer.move_lines(false));
    assert!(buffer.move_lines(false));
    assert_eq!(buffer.text(), "one\nthree\ntwo");
    assert!(!buffer.move_lines(false), "already last");
}

#[test]
fn a_selection_ending_at_a_line_start_leaves_that_line_out() {
    let mut buffer = selecting("a\nb\nc", 0..4);
    buffer.move_lines(false);
    assert_eq!(buffer.text(), "c\na\nb");
}

#[test]
fn duplicating_copies_below_and_deleting_takes_the_break_too() {
    let mut buffer = at("one\ntwo", 1);
    buffer.duplicate_lines();
    assert_eq!(buffer.text(), "one\none\ntwo");
    assert_eq!(buffer.row_of(buffer.cursor), 1, "the copy is selected");
    buffer.delete_lines();
    assert_eq!(buffer.text(), "one\ntwo");
    buffer.select_to(buffer.offset_at(1, 0), false);
    buffer.delete_lines();
    assert_eq!(
        buffer.text(),
        "one",
        "the last line takes the break before it"
    );
    buffer.delete_lines();
    assert_eq!(buffer.text(), "");
}

#[test]
fn find_ignores_ascii_case() {
    let mut buffer = Buffer::new("Alpha\nbeta alpha\nĐà");
    assert_eq!(buffer.find_all("ALPHA", 10), [0..5, 11..16]);
    assert_eq!(buffer.find_all("alpha", 1).len(), 1, "bounded");
    assert_eq!(
        buffer.find_all("Đà", 10),
        vec![Range { start: 17, end: 21 }]
    );
    assert!(buffer.find_all("đà", 10).is_empty(), "exact outside ASCII");
    assert!(buffer.find_all("", 10).is_empty());
    buffer.select_range(11..16);
    assert_eq!(buffer.selected(), "alpha");
}

#[test]
fn formatting_edits_apply_as_one_step_and_keep_the_caret() {
    let mut buffer = at("fn  a(){}\nfn b(){}", 12);
    // Last first, as a server's edits are sorted for applying.
    let edits = [(18..18, "\n".to_owned()), (2..4, " ".to_owned())];
    assert!(buffer.apply_edits(&edits));
    assert_eq!(buffer.text(), "fn a(){}\nfn b(){}\n");
    assert_eq!(buffer.cursor, 12);
    assert!(
        !buffer.apply_edits(&[(0..0, String::new())]),
        "nothing changed"
    );
    assert!(buffer.undo());
    assert_eq!(buffer.text(), "fn  a(){}\nfn b(){}");
    // Edits out of order or past the end are skipped.
    assert!(!buffer.apply_edits(&[(99..100, "x".to_owned())]));
    buffer.replace(3..4, "x");
    assert_eq!(buffer.text(), "fn xa(){}\nfn b(){}");
    assert_eq!(buffer.cursor, 4);
}
