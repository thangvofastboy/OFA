use std::{collections::BTreeSet, path::Path};

fn read(relative: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(relative)).unwrap()
}

fn between<'a>(text: &'a str, start: &str, end: &str) -> &'a str {
    let from = text.find(start).unwrap() + start.len();
    &text[from..from + text[from..].find(end).unwrap()]
}

fn keys(block: &str) -> BTreeSet<String> {
    block
        .split(['{', ',', '\n'])
        .filter_map(|part| {
            part.split_once(": \"")
                .map(|(key, _)| key.trim().to_owned())
        })
        .collect()
}

#[test]
fn both_languages_cover_every_key_the_page_and_script_use() {
    let js = read("assets/remote/app.js");
    let en = keys(between(&js, "    en: {\n", "    },\n"));
    let vi = keys(between(&js, "    vi: {\n", "    },\n"));
    assert_eq!(en, vi);
    let html = read("assets/remote/index.html");
    for part in html.split(" data-t=\"").skip(1) {
        let key = part.split('"').next().unwrap();
        assert!(en.contains(key), "missing text for {key}");
    }
    for palette in ["navy", "teal", "indigo", "sunset", "forest", "rose"] {
        assert!(en.contains(&format!("pal_{palette}")), "{palette}");
    }
}

#[test]
fn every_icon_the_page_names_is_drawn() {
    let js = read("assets/remote/app.js");
    let html = read("assets/remote/index.html");
    for part in html.split("data-i=\"").skip(1) {
        let name = part.split('"').next().unwrap();
        assert!(js.contains(&format!("{name}: \"")), "no icon {name}");
    }
}

#[test]
fn dark_mode_follows_the_system_unless_a_theme_is_chosen() {
    let css = read("assets/remote/app.css");
    assert!(css.contains(r#":root:not([data-theme="light"])"#));
    assert!(css.contains(r#":root[data-theme="dark"]"#));
    for palette in ["navy", "indigo", "sunset", "forest", "rose"] {
        assert!(css.contains(&format!(r#"[data-palette="{palette}"]"#)));
    }
}

#[test]
fn the_phone_and_the_desktop_default_theme_share_one_palette() {
    let css = read("assets/remote/app.css");
    let theme = crate::config::Theme::default();
    let hex = |color: u32| format!("#{color:06x}");
    let dark = between(&css, r#":root[data-theme="dark"] {"#, "}");
    for (token, color) in [
        ("--bg", theme.background),
        ("--surface", theme.surface),
        ("--raised", theme.active),
        ("--ink", theme.foreground),
        ("--muted", theme.muted),
    ] {
        assert!(
            dark.contains(&format!("{token}: {};", hex(color))),
            "{token}"
        );
    }
    let navy = between(&css, r#":root[data-palette="navy"] {"#, "}");
    assert!(navy.contains(&format!("--a-dark: {};", hex(theme.primary()))));
}

#[test]
fn other_built_in_themes_keep_their_own_accent() {
    let default = crate::config::Theme::default();
    for name in crate::config::Theme::BUILTIN_NAMES
        .iter()
        .filter(|name| **name != "Default")
    {
        let theme = crate::config::Theme::builtin(name).unwrap();
        assert_ne!(theme.accent, default.accent, "{name}");
    }
}

#[test]
fn the_hidden_attribute_beats_every_display_rule() {
    // The lock screen and the key list set `display`; without this rule they
    // never hide.
    assert!(read("assets/remote/app.css").contains("[hidden] { display: none !important; }"));
}
