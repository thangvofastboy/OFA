use crate::sidebar::search::find;

#[test]
fn a_word_typed_without_marks_finds_the_marked_one_and_covers_whole_letters() {
    let text = "Cài đặt Tiếng Việt";
    for (query, expected) in [
        ("dat", "đặt"),
        ("viet", "Việt"),
        ("tieng", "Tiếng"),
        ("cai", "Cài"),
    ] {
        let range = find(text, query).unwrap_or_else(|| panic!("{query}"));
        assert!(text.is_char_boundary(range.start) && text.is_char_boundary(range.end));
        assert_eq!(&text[range], expected, "{query}");
    }
}

#[test]
fn marks_in_the_query_still_match_and_a_wrong_mark_is_not_a_match() {
    assert_eq!(find("Tiếng Việt", "tiếng").map(|r| r.start), Some(0));
    assert_eq!(
        find("Tiếng Việt", "VIỆT").map(|r| r.start),
        Some("Tiếng ".len())
    );
    assert!(find("Tiếng Việt", "xyz").is_none());
    assert!(find("Tiếng Việt", "").is_none());
}
