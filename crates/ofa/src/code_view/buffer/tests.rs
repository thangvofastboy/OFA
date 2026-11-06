use super::*;

fn at(text: &str, cursor: usize) -> Buffer {
    let mut buffer = Buffer::new(text);
    buffer.select_to(cursor, false);
    buffer
}

#[test]
fn lines_are_indexed_without_their_breaks() {
    let buffer = Buffer::new("one\ntwo\n\nfour");
    assert_eq!(buffer.line_count(), 4);
    assert_eq!(buffer.line(0), "one");
    assert_eq!(buffer.line(2), "");
    assert_eq!(buffer.line(3), "four");
    assert_eq!(buffer.row_of(0), 0);
    assert_eq!(buffer.row_of(4), 1);
    assert_eq!(buffer.row_of(9), 3);
    // A trailing break leaves an empty last line, as an editor shows it.
    assert_eq!(Buffer::new("a\n").line_count(), 2);
    assert_eq!(Buffer::new("").line_count(), 1);
}

#[test]
fn crlf_files_are_edited_with_lf_and_written_back_with_crlf() {
    let mut buffer = Buffer::new("a\r\nb\r\n");
    assert_eq!(buffer.ending, Ending::CrLf);
    assert_eq!(buffer.text(), "a\nb\n");
    buffer.select_to(1, false);
    buffer.newline();
    assert_eq!(buffer.contents(), "a\r\n\r\nb\r\n");
    assert_eq!(Buffer::new("a\nb").contents(), "a\nb");
}

/// A file mixing CRLF and LF lines is saved exactly as read, not with every
/// line rewritten to CRLF.
#[test]
fn mixed_line_endings_are_kept_as_read() {
    let mixed = "a\r\nb\nc\r\n";
    let buffer = Buffer::new(mixed);
    assert_eq!(buffer.ending, Ending::Lf);
    assert_eq!(buffer.contents(), mixed);
}

#[test]
fn typing_replaces_the_selection_and_undoes_as_one_word() {
    let mut buffer = at("let x;", 4);
    buffer.select_to(5, true);
    for c in ["v", "a", "l"] {
        buffer.insert(c);
    }
    assert_eq!(buffer.text(), "let val;");
    assert!(buffer.is_dirty());
    assert!(buffer.undo());
    assert_eq!(buffer.text(), "let x;");
    assert_eq!(buffer.selection(), 4..5);
    assert!(!buffer.is_dirty(), "undone back to the file's text");
    assert!(buffer.redo());
    assert_eq!(buffer.text(), "let val;");
    assert!(!buffer.redo());
}

#[test]
fn a_move_between_keystrokes_starts_a_new_undo_step() {
    let mut buffer = at("", 0);
    buffer.insert("a");
    buffer.move_left(false, false);
    buffer.insert("b");
    assert_eq!(buffer.text(), "ba");
    buffer.undo();
    assert_eq!(buffer.text(), "a");
    buffer.undo();
    assert_eq!(buffer.text(), "");
}

#[test]
fn newline_keeps_the_line_indentation() {
    let mut buffer = at("    fn a() {", 12);
    buffer.newline();
    assert_eq!(buffer.text(), "    fn a() {\n    ");
    assert_eq!(buffer.cursor, buffer.text().len());
    let mut tabs = at("\tx", 2);
    tabs.newline();
    assert_eq!(tabs.text(), "\tx\n\t");
}

#[test]
fn tab_follows_the_file_indentation_and_shifts_selected_lines() {
    let mut spaces = at("a\nb", 0);
    spaces.indent();
    assert_eq!(spaces.text(), "    a\nb");
    let mut tabs = Buffer::new("\tx\n\ty\nz");
    tabs.select_to(0, false);
    tabs.indent();
    assert_eq!(tabs.text(), "\t\tx\n\ty\nz");
    let mut lines = Buffer::new("a\nb\nc");
    lines.select_to(0, false);
    lines.select_to(3, true);
    lines.indent();
    assert_eq!(lines.text(), "    a\n    b\nc");
    assert_eq!(lines.selection(), 0..11);
    lines.outdent();
    assert_eq!(lines.text(), "a\nb\nc");
    lines.outdent();
    assert_eq!(lines.text(), "a\nb\nc", "nothing left to remove");
}

#[test]
fn deletion_takes_whole_graphemes_and_words() {
    // "ế" decomposed: e, circumflex, acute.
    let word = "vi\u{65}\u{302}\u{301}t";
    let mut buffer = at(word, word.len() - 1);
    buffer.delete_backward(false);
    assert_eq!(buffer.text(), "vit");
    let mut words = at("one two  three", 14);
    words.delete_backward(true);
    assert_eq!(words.text(), "one two  ");
    words.select_to(4, false);
    words.delete_forward(true);
    assert_eq!(words.text(), "one   ");
    let mut line = at("keep\n    gone", 13);
    line.delete_to_line_start();
    assert_eq!(line.text(), "keep\n");
}

#[test]
fn vertical_moves_keep_the_column_across_short_lines() {
    let mut buffer = at("abcdef\nab\nabcdef", 5);
    buffer.move_rows(1, false);
    assert_eq!(buffer.cursor, 9, "end of the short line");
    buffer.move_rows(1, false);
    assert_eq!(buffer.cursor, 15, "column 5 again");
    buffer.move_rows(1, false);
    assert_eq!(buffer.cursor, buffer.text().len(), "past the last line");
    buffer.move_rows(-10, true);
    assert_eq!(buffer.cursor, 0);
    assert_eq!(buffer.selection(), 0..buffer.text().len());
}

#[test]
fn home_toggles_between_the_indentation_and_the_line_start() {
    let mut buffer = at("    code", 8);
    buffer.move_home(false);
    assert_eq!(buffer.cursor, 4);
    buffer.move_home(false);
    assert_eq!(buffer.cursor, 0);
    buffer.move_end(true);
    assert_eq!(buffer.selection(), 0..8);
}

#[test]
fn arrows_collapse_a_selection_to_its_edge() {
    let mut buffer = at("hello", 1);
    buffer.select_to(4, true);
    buffer.move_left(false, false);
    assert_eq!(buffer.selection(), 1..1);
    buffer.select_to(4, true);
    buffer.move_right(false, false);
    assert_eq!(buffer.selection(), 4..4);
    buffer.move_right(false, true);
    assert_eq!(buffer.cursor, 5);
    buffer.move_left(false, true);
    assert_eq!(buffer.cursor, 0);
}

#[test]
fn double_click_selects_a_word() {
    let mut buffer = Buffer::new("let some_name = 1;");
    buffer.select_word(6);
    assert_eq!(buffer.selected(), "some_name");
}

#[test]
fn ime_composition_marks_then_commits_one_undo_step() {
    // Telex: "a", "a" composes "â", then "s" makes "ấ".
    let mut buffer = at("x", 1);
    buffer.compose(None, "a", true, Some(1..1));
    assert_eq!(buffer.marked, Some(1..2));
    buffer.compose(None, "\u{e2}", true, Some(1..1));
    assert_eq!(buffer.text(), "x\u{e2}");
    assert_eq!(buffer.marked, Some(1..3));
    buffer.compose(None, "\u{1ea5}", false, None);
    assert_eq!(buffer.text(), "x\u{1ea5}");
    assert_eq!(buffer.marked, None);
    assert_eq!(buffer.cursor, buffer.text().len());
    buffer.undo();
    assert_eq!(buffer.text(), "x");
}

#[test]
fn ime_ranges_are_utf16_of_the_whole_text() {
    let mut buffer = at("\u{1f600}ab", 0);
    assert_eq!(buffer.byte_range(2..3), 4..5);
    buffer.compose(Some(2..3), "Z", false, None);
    assert_eq!(buffer.text(), "\u{1f600}Zb");
    assert_eq!(buffer.utf16(buffer.cursor), 3);
    // Out of range and reversed requests are clamped.
    assert_eq!(
        buffer.byte_range(Range { start: 9, end: 1 }),
        4..buffer.text().len()
    );
}

#[test]
fn reload_keeps_the_caret_line_and_column() {
    let mut buffer = at("one\ntwo\nthree", 6);
    buffer.insert("!");
    buffer.reload("zero\none\ntwo\nthree");
    assert_eq!(buffer.text(), "zero\none\ntwo\nthree");
    assert_eq!(buffer.row_of(buffer.cursor), 1);
    assert_eq!(buffer.cursor, 5 + 3, "row 1, column 3, as before");
    assert!(!buffer.is_dirty());
    assert!(!buffer.undo(), "the old history is of other text");
}

#[test]
fn saving_marks_only_the_text_that_was_written() {
    let mut buffer = at("a", 1);
    buffer.insert("b");
    let written = buffer.text().to_owned();
    buffer.insert("c");
    buffer.mark_saved(written);
    assert!(buffer.is_dirty(), "typed while it was written");
    buffer.delete_backward(false);
    assert!(!buffer.is_dirty());
}

#[test]
fn cut_takes_the_selection_only() {
    let mut buffer = at("abc", 1);
    assert_eq!(buffer.cut(), None);
    buffer.select_to(3, true);
    assert_eq!(buffer.cut().as_deref(), Some("bc"));
    assert_eq!(buffer.text(), "a");
    buffer.select_all();
    assert_eq!(buffer.selected(), "a");
}

#[test]
fn the_undo_history_is_bounded() {
    let mut buffer = Buffer::new("");
    for _ in 0..MAX_UNDO + 20 {
        buffer.newline();
    }
    let mut undone = 0;
    while buffer.undo() {
        undone += 1;
    }
    assert_eq!(undone, MAX_UNDO);
}

mod carets;
mod lines;
mod pairs;
