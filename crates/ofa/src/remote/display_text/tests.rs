use super::*;

#[test]
fn controls_and_invisible_formatting_become_spaces() {
    for hidden in [
        '\u{7}',
        '\u{1b}',
        '\u{200B}',
        '\u{200D}',
        '\u{200F}',
        '\u{202A}',
        '\u{202E}',
        '\u{2066}',
        '\u{2069}',
        '\u{FEFF}',
        '\u{2028}',
        '\u{00AD}',
        '\u{E0041}',
    ] {
        let text = format!("a{hidden}b");
        assert_eq!(printable(&text, 10), "a b", "{:04X}", hidden as u32);
    }
    assert_eq!(printable("main · 界 é", 20), "main · 界 é");
}

#[test]
fn printable_is_bounded_in_characters() {
    assert_eq!(printable("界界界界", 2), "界界");
}

#[test]
fn an_excerpt_says_when_it_was_cut() {
    assert_eq!(excerpt("  Ship it  ", 20), "Ship it");
    assert_eq!(excerpt("abcdef", 6), "abcdef");
    assert_eq!(excerpt("abcdefg", 6), "abcde…");
    assert_eq!(excerpt("abc   defg", 6), "abc…");
    assert_eq!(excerpt("a\u{202E}gnp.exe", 40), "a gnp.exe");
}
