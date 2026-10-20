use super::*;

#[test]
fn the_two_tables_line_up_one_for_one() {
    assert_eq!(FROM.chars().count(), TO.chars().count());
    assert!(TO.is_ascii());
}

#[test]
fn vietnamese_words_fold_to_what_a_keyboard_without_marks_types() {
    for (with, without) in [
        ("Tiếng Việt", "Tieng Viet"),
        ("Cài đặt", "Cai dat"),
        ("Đăng nhập", "Dang nhap"),
        ("người dùng", "nguoi dung"),
        ("đường dẫn", "duong dan"),
        ("ƯỚC MƠ", "UOC MO"),
        ("Ơ Ư Đ", "O U D"),
    ] {
        assert_eq!(fold(with), without);
    }
}

#[test]
fn every_vietnamese_letter_folds_and_keeps_its_case() {
    for (from, to) in FROM.chars().zip(TO.chars()) {
        assert_eq!(fold_char(from), to);
        let upper: Vec<char> = from.to_uppercase().collect();
        assert_eq!(upper.len(), 1, "{from}");
        assert_eq!(fold_char(upper[0]), to.to_ascii_uppercase());
    }
}

#[test]
fn other_text_is_left_alone_and_the_length_never_changes() {
    for text in ["plain ASCII 123", "日本語", "ñandú é", "a\u{301}", ""] {
        let folded = fold(text);
        assert_eq!(folded.chars().count(), text.chars().count());
    }
    assert_eq!(fold("plain ASCII 123"), "plain ASCII 123");
    assert_eq!(fold("日本語"), "日本語");
    // A combining mark stays, so nothing is dropped.
    assert_eq!(fold("a\u{301}"), "a\u{301}");
}
