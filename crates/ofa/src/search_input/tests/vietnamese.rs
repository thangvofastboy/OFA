use super::*;

/// "ế" as one letter, and as e + circumflex + acute.
const PRECOMPOSED: &str = "ế";
const DECOMPOSED: &str = "e\u{302}\u{301}";

fn editing(text: &str) -> Editing {
    let mut edit = Editing::default();
    edit.replace(None, text, false, None);
    edit
}

#[test]
fn a_decomposed_letter_moves_as_one_step_both_ways() {
    let text = format!("Vi{DECOMPOSED}t");
    let mut edit = editing(&text);
    // From the end: back over "t", then over the whole "ế", then "i", "V".
    let mut stops = vec![edit.cursor];
    while edit.cursor > 0 {
        edit.select_to(edit.previous(), false);
        stops.push(edit.cursor);
    }
    assert_eq!(stops.len(), 5);
    for stop in &stops {
        assert!(text.is_char_boundary(*stop));
    }
    // Forward again, the same four steps.
    let mut forward = 0;
    edit.select_to(0, false);
    while edit.cursor < text.len() {
        edit.select_to(edit.next(), false);
        forward += 1;
    }
    assert_eq!(forward, 4);
}

#[test]
fn a_precomposed_letter_behaves_the_same_as_a_decomposed_one() {
    for letter in [PRECOMPOSED, DECOMPOSED] {
        let mut edit = editing(&format!("a{letter}"));
        let end = edit.cursor;
        assert_eq!(edit.previous(), 1, "{letter:?}");
        edit.select_to(1, false);
        assert_eq!(edit.next(), end, "{letter:?}");
    }
}

#[test]
fn a_whole_vietnamese_phrase_walks_without_splitting_a_character() {
    let text = "Tiếng Việt: đăng nhập, người dùng, đường dẫn";
    let mut edit = editing(text);
    while edit.cursor > 0 {
        let before = edit.cursor;
        edit.select_to(edit.previous(), false);
        assert!(edit.cursor < before);
        assert!(text.is_char_boundary(edit.cursor));
    }
    while edit.cursor < text.len() {
        let before = edit.cursor;
        edit.select_to(edit.next(), false);
        assert!(edit.cursor > before);
        assert!(text.is_char_boundary(edit.cursor));
    }
}

#[test]
fn composing_a_telex_word_marks_and_then_commits_it() {
    let mut edit = Editing::default();
    // The IME shows "viet" while typing, then "việt" as the mark lands.
    edit.replace(None, "viet", true, None);
    assert_eq!(edit.marked, Some(0..4));
    edit.replace(None, "việt", true, None);
    assert_eq!(edit.text, "việt");
    assert_eq!(edit.marked, Some(0.."việt".len()));
    assert!(!edit.replace(None, "việt", false, None));
    assert_eq!(edit.marked, None);
    assert_eq!(edit.cursor, "việt".len());
}
