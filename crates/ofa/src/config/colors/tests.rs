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
