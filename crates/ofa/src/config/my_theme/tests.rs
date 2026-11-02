use super::*;
use core::prelude::v1::test;

#[test]
fn a_saved_theme_reads_back_with_its_chrome_colours() -> anyhow::Result<()> {
    let theme = Theme {
        surface: 0x101820,
        accent: Some(0xec4899),
        danger: Some(0xff0000),
        ..Theme::default()
    };
    let dir = tempfile::tempdir()?;
    let path = save_in(dir.path(), " Mine ", &theme)?;
    assert_eq!(
        path.file_name().and_then(|name| name.to_str()),
        Some("Mine")
    );
    let read = Theme::parse_ghostty(&std::fs::read_to_string(&path)?)?;
    assert_eq!(read.background, theme.background);
    assert_eq!(read.surface, 0x101820);
    assert_eq!(read.primary(), 0xec4899);
    assert_eq!(read.palette[..16], theme.palette[..16]);
    Ok(())
}

#[test]
fn names_that_are_not_plain_file_names_are_refused() {
    for bad in [
        "",
        "  ",
        ".hidden",
        "a/b",
        "a\\b",
        "tab\tname",
        &"x".repeat(65),
    ] {
        assert!(!valid_name(bad), "{bad:?}");
    }
    assert!(valid_name("Midnight Mine"));
    let dir = std::env::temp_dir();
    assert!(matches!(
        save_in(&dir, "../escape", &Theme::default()),
        Err(crate::Error::MyTheme(Error::Name))
    ));
}
