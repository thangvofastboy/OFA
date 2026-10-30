use super::*;
use core::prelude::v1::test;

#[test]
fn hex_colours_parse_with_or_without_the_hash() {
    assert_eq!(parse("#3b82f6"), Some(0x3b82f6));
    assert_eq!(parse("3B82F6"), Some(0x3b82f6));
    assert_eq!(parse("#3b82f"), None);
    assert_eq!(parse("blue"), None);
    assert_eq!(format(0x0b1324), "#0b1324");
}

#[test]
fn chosen_colours_lie_over_the_theme_and_the_rest_stay() {
    let colors = Colors {
        accent: Some(Hex(0xec4899)),
        background: Some(Hex(0x0b1324)),
        danger: Some(Hex(0xff0000)),
        ..Colors::default()
    };
    let mut theme = Theme::default();
    let before = theme.clone();
    colors.apply(&mut theme);
    assert_eq!(theme.primary(), 0xec4899);
    assert_eq!(theme.background, 0x0b1324);
    assert_eq!(theme.danger, Some(0xff0000));
    assert_eq!(theme.foreground, before.foreground);
    assert_eq!(theme.surface, before.surface);
}

#[test]
fn every_key_reads_its_own_field_and_offers_swatches() {
    let mut keys: Vec<&str> = ColorKey::ALL.iter().map(|key| key.key()).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), ColorKey::ALL.len(), "keys are unique");
    for key in ColorKey::ALL {
        assert!(!swatches(key.kind()).is_empty(), "{key:?}");
        assert_eq!(key.of(&Colors::default()), None);
    }
}

#[test]
fn high_contrast_keeps_a_chosen_colour_exactly() {
    let colors = Colors {
        active: Some(Hex(0x1c2b4a)),
        muted: Some(Hex(0xa9b8d0)),
        ..Colors::default()
    };
    let theme = Theme::default().finished(crate::contrast::Contrast::High, &colors);
    assert_eq!(theme.active, 0x1c2b4a);
    assert_eq!(theme.muted, 0xa9b8d0);
}

#[test]
fn hard_to_read_parts_report_their_contrast() {
    let mut theme = Theme::default();
    assert_eq!(ColorKey::Foreground.low_contrast(&theme), None);
    theme.foreground = theme.background;
    let contrast = ColorKey::Foreground.low_contrast(&theme);
    assert!(contrast.is_some_and(|contrast| contrast < 1.1));
    // The ground is blamed too, since text is read on it.
    assert!(ColorKey::Background.low_contrast(&theme).is_some());
}

#[test]
fn set_and_current_agree_for_every_part() {
    // Errors and warnings are lifted to stay readable, so they need not match.
    let exact = ColorKey::ALL
        .iter()
        .filter(|key| !matches!(key, ColorKey::Danger | ColorKey::Warning));
    for &key in exact {
        let mut theme = Theme::default();
        key.set(&mut theme, 0x123456);
        assert_eq!(key.current(&theme), 0x123456, "{}", key.key());
    }
}

#[test]
fn a_side_lies_over_every_theme_only_on_its_own_themes() {
    let colors = Colors {
        accent: Some(Hex(0x111111)),
        light: Shade {
            accent: Some(Hex(0x2563eb)),
            ..Shade::default()
        },
        dark: Shade {
            accent: Some(Hex(0x6cb6ff)),
            muted: Some(Hex(0x999999)),
            ..Shade::default()
        },
        ..Colors::default()
    };
    let mut dark = Theme::default();
    colors.apply(&mut dark);
    assert_eq!((dark.primary(), dark.muted), (0x6cb6ff, 0x999999));
    let mut light = Theme {
        background: 0xfafaf9,
        ..Theme::default()
    };
    let muted = light.muted;
    colors.apply(&mut light);
    assert_eq!((light.primary(), light.muted), (0x2563eb, muted));
    assert_eq!(ColorKey::Accent.chosen(&colors, Scope::All), Some(0x111111));
}

#[test]
fn colours_save_into_their_own_table_and_read_back() -> anyhow::Result<()> {
    let mut document = toml_edit::DocumentMut::new();
    write(&mut document, ColorKey::Accent, Scope::All, Some(0xec4899))?;
    write(&mut document, ColorKey::Accent, Scope::Dark, Some(0x6cb6ff))?;
    write(&mut document, ColorKey::Muted, Scope::Light, Some(0x57534e))?;
    write(&mut document, ColorKey::Muted, Scope::Light, None)?;
    let text = document.to_string();
    assert!(text.contains("[colors.dark]"), "{text}");
    let colors: Colors = toml::from_str::<toml::Table>(&text)?["colors"]
        .clone()
        .try_into()?;
    assert_eq!(colors.accent, Some(Hex(0xec4899)));
    assert_eq!(colors.dark.accent, Some(Hex(0x6cb6ff)));
    assert_eq!(colors.light, Shade::default());
    // The table written whole keeps the sides too.
    let mut whole = toml_edit::DocumentMut::new();
    whole.insert("colors", toml_edit::Item::Table(colors.table()));
    let again: Colors = toml::from_str::<toml::Table>(&whole.to_string())?["colors"]
        .clone()
        .try_into()?;
    assert_eq!(again, colors);
    Ok(())
}
