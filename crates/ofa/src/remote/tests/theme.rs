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
    for palette in ["teal", "indigo", "sunset", "forest", "rose"] {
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
    for palette in ["indigo", "sunset", "forest", "rose"] {
        assert!(css.contains(&format!(r#"[data-palette="{palette}"]"#)));
    }
}
