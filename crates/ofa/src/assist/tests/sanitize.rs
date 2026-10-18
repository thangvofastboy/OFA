use super::*;

#[test]
fn escapes_and_control_characters_are_removed() {
    let clean = sanitize(
        "\u{1b}[31mred\u{1b}[0m \u{1b}]0;title\u{7}ok\r\nline\u{0}two\tend",
        1000,
    );
    assert_eq!(clean.text, "red ok\nlinetwo\tend");
    assert!(!clean.truncated);
}

#[test]
fn secrets_are_masked() {
    let cases = [
        ("token ghp_abcdef123456 used", "token [redacted] used"),
        ("key=sk-live-123", "key=[redacted]"),
        ("PASSWORD=hunter2 next", "PASSWORD=[redacted] next"),
        ("password: hunter2 next", "password: [redacted] next"),
        (
            "Authorization: Bearer abc.def.ghi",
            "Authorization: Bearer [redacted]",
        ),
        ("aws AKIAABCDEFGHIJKLMNOP here", "aws [redacted] here"),
        ("plain text stays", "plain text stays"),
    ];
    for (input, expected) in cases {
        assert_eq!(sanitize(input, 1000).text, expected, "{input}");
    }
}

#[test]
fn long_input_keeps_its_end_on_a_character_boundary() {
    let input = format!("{}{}", "é".repeat(100), "tail");
    let clean = sanitize(&input, 21);
    assert!(clean.truncated);
    assert!(clean.text.len() <= 21);
    assert!(clean.text.ends_with("tail"));
}
