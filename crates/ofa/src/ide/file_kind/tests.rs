use super::*;

#[test]
fn files_take_their_kinds_hue() {
    assert_eq!(hue("main.rs"), Some(Hue::Red));
    assert_eq!(hue("App.TSX"), Some(Hue::Blue), "case does not matter");
    assert_eq!(hue("Cargo.toml"), Some(Hue::Magenta));
    assert_eq!(hue("Dockerfile"), Some(Hue::Cyan), "known by name");
    assert_eq!(
        hue("archive.tar.json"),
        Some(Hue::Yellow),
        "the last extension"
    );
}

#[test]
fn unknown_kinds_and_dotfiles_stay_plain() {
    assert_eq!(hue("Cargo.lock"), None);
    assert_eq!(hue(".gitignore"), None);
    assert_eq!(hue("LICENSE"), None);
    assert_eq!(hue(".rs"), None);
}

#[test]
fn each_kind_is_listed_once() {
    for table in [EXTENSIONS, NAMES] {
        let mut keys: Vec<&str> = table.iter().map(|(key, _)| *key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), table.len());
        assert!(
            table
                .iter()
                .all(|(key, _)| key.to_ascii_lowercase() == *key)
        );
    }
}
