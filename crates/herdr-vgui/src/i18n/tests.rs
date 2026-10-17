#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn fill_replaces_placeholders_in_order_and_by_index() {
    assert_eq!(fill("Close {} of {}", &[&2, &5]), "Close 2 of 5");
    assert_eq!(fill("{1} trên {0}", &[&"a", &"b"]), "b trên a");
    assert_eq!(fill("{{literal}} {}", &[&1]), "{literal} 1");
    // A missing argument leaves the placeholder visible rather than panicking.
    assert_eq!(fill("{} {}", &[&1]), "1 {}");
}

#[test]
fn english_returns_the_label_as_written() {
    assert_eq!(lookup(Language::English, "Settings"), "Settings");
}

#[test]
fn vietnamese_falls_back_to_english_when_untranslated() {
    assert_eq!(
        lookup(Language::Vietnamese, "\u{0}no such label"),
        "\u{0}no such label"
    );
}

#[test]
fn vietnamese_table_translates_known_labels() {
    assert_eq!(lookup(Language::Vietnamese, "Settings"), "Cài đặt");
}

#[test]
fn table_unescapes_and_skips_comments() {
    let table = parse(&["# comment\nA\\nB\tC\\tD\nno tab here\n"]);
    assert_eq!(table.get("A\nB").copied(), Some("C\tD"));
    assert_eq!(table.len(), 1);
}

#[test]
fn language_parses_from_config_keys() {
    #[derive(Deserialize)]
    struct File {
        language: Language,
    }
    for language in Language::ALL {
        let file: File = toml::from_str(&format!("language = \"{}\"", language.key())).unwrap();
        assert_eq!(file.language, language);
    }
}
