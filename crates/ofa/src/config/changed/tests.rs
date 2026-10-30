use super::*;
use core::prelude::v1::test;

const FILE: &str = "# mine\ntheme = \"Nord\"\nsmooth_scroll = false\n\n[colors]\naccent = \"#ec4899\"\n\n[colors.dark]\nbackground = \"#0b1324\"\n\n[status_bar]\ntheme = \"icon\"\n";

#[test]
fn every_key_is_listed_by_its_dotted_path() {
    let keys: Vec<(String, String)> = list(FILE)
        .into_iter()
        .map(|changed| (changed.key(), changed.value))
        .collect();
    assert_eq!(
        keys,
        [
            ("theme".into(), "\"Nord\"".into()),
            ("smooth_scroll".into(), "false".into()),
            ("colors.accent".into(), "\"#ec4899\"".into()),
            ("colors.dark.background".into(), "\"#0b1324\"".into()),
            ("status_bar.theme".into(), "\"icon\"".into()),
        ]
    );
    assert!(list("not = [valid").is_empty());
    let long = format!("editor_command = \"{}\"\n", "x".repeat(200));
    assert!(list(&long)[0].value.chars().count() <= MAX_VALUE);
}

#[test]
fn unsetting_a_key_drops_the_tables_it_empties() -> anyhow::Result<()> {
    let mut document = FILE.parse::<toml_edit::DocumentMut>()?;
    let path = |key: &str| key.split('.').map(str::to_owned).collect::<Vec<_>>();
    unset(&mut document, &path("colors.dark.background"))?;
    unset(&mut document, &path("status_bar.theme"))?;
    unset(&mut document, &path("no.such.key"))?;
    let text = document.to_string();
    assert!(text.contains("# mine"), "{text}");
    assert!(!text.contains("[colors.dark]"), "{text}");
    assert!(!text.contains("[status_bar]"), "{text}");
    assert!(text.contains("accent = \"#ec4899\""), "{text}");
    Ok(())
}
