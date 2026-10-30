use super::super::Hex;
use super::*;
use core::prelude::v1::test;

#[test]
fn exported_colours_import_back_the_same() -> anyhow::Result<()> {
    let colors = Colors {
        accent: Some(Hex(0xec4899)),
        background: Some(Hex(0x0b1324)),
        dark: super::super::Shade {
            muted: Some(Hex(0xa9b8d0)),
            ..Default::default()
        },
        ..Colors::default()
    };
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("mine.toml");
    export(&path, &colors, "Midnight Navy")?;
    let text = fs::read_to_string(&path)?;
    assert!(text.contains("accent = \"#ec4899\""), "{text}");
    assert!(!text.contains("surface"), "unset parts are left out");
    assert_eq!(import(&path)?, colors);
    Ok(())
}

#[test]
fn a_whole_config_imports_its_colours_and_bad_files_are_refused() -> anyhow::Result<()> {
    let path = Path::new("x.toml");
    let colors = parse("theme = \"Nord\"\n[colors]\nmuted = \"#999999\"\n", path)?;
    assert_eq!(colors.muted, Some(Hex(0x999999)));
    assert!(matches!(
        parse("theme = \"Nord\"\n", path),
        Err(Error::Empty { .. })
    ));
    assert!(matches!(
        parse("[colors]\naccent = \"pink\"\n", path),
        Err(Error::Parse { .. })
    ));
    assert!(matches!(
        parse("[colors]\nglow = \"#ffffff\"\n", path),
        Err(Error::Parse { .. })
    ));

    let dir = tempfile::tempdir()?;
    let large = dir.path().join("large.toml");
    fs::write(&large, "#".repeat(MAX_BYTES as usize + 1))?;
    assert!(matches!(import(&large), Err(Error::TooLarge { .. })));
    assert!(matches!(
        import(&dir.path().join("missing.toml")),
        Err(Error::Read { .. })
    ));
    Ok(())
}

#[test]
fn an_imported_set_replaces_the_whole_colors_table() -> anyhow::Result<()> {
    use crate::config::{Config, preferences::Preference};
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("config-gpui.toml");
    fs::write(&path, "theme = \"Nord\"\n[colors]\naccent = \"#ec4899\"\n")?;
    let imported = Colors {
        muted: Some(Hex(0x999999)),
        ..Colors::default()
    };
    Config::save_preference_path(Preference::Colors(Box::new(imported)), &path)?;
    let config = Config::parse(&fs::read_to_string(&path)?)?;
    assert_eq!(config.colors, imported);
    assert_eq!(config.theme, "Nord");
    Ok(())
}
