use super::*;

#[test]
fn opening_brackets_and_quotes_bring_their_pair() {
    let mut buffer = at("", 0);
    assert!(buffer.type_paired("("));
    assert_eq!((buffer.text(), buffer.cursor), ("()", 1));
    // Typing the closing one steps over it.
    assert!(buffer.type_paired(")"));
    assert_eq!((buffer.text(), buffer.cursor), ("()", 2));
    assert!(buffer.type_paired("\""));
    assert_eq!(buffer.text(), "()\"\"");
    // Backspace between an empty pair takes both.
    assert!(buffer.delete_pair());
    assert_eq!(buffer.text(), "()");
}

#[test]
fn pairs_stay_out_of_words_and_wrap_a_selection() {
    // An apostrophe after a letter, or a bracket before a word, is typed alone.
    let mut buffer = at("don", 3);
    assert!(!buffer.type_paired("'"));
    let mut buffer = at("word", 0);
    assert!(!buffer.type_paired("("));
    let mut buffer = at("value", 0);
    buffer.select_to(5, true);
    assert!(buffer.type_paired("["));
    assert_eq!(buffer.text(), "[value]");
    assert_eq!(buffer.selected(), "value");
    assert!(buffer.undo());
    assert_eq!(buffer.text(), "value");
}

#[test]
fn the_bracket_at_the_caret_finds_its_match() {
    let buffer = at("f(a[1], (b))", 1);
    assert_eq!(buffer.matching_brackets(), Some((1..2, 11..12)));
    let buffer = at("f(a[1], (b))", 12);
    assert_eq!(buffer.matching_brackets(), Some((11..12, 1..2)));
    let buffer = at("f(a", 1);
    assert_eq!(buffer.matching_brackets(), None);
}
