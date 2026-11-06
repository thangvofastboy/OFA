use super::*;

/// Every bundled file is a font the system will take, and its families are
/// the ones the defaults name.
#[test]
fn bundled_files_are_fonts_of_the_default_families() {
    let mut families = std::collections::BTreeSet::new();
    for data in FONTS {
        let font = skrifa::FontRef::new(data);
        assert!(font.is_ok(), "a bundled file does not parse as a font");
        use skrifa::{MetadataProvider, string::StringId};
        if let Ok(font) = font
            && let Some(name) = font
                .localized_strings(StringId::FAMILY_NAME)
                .english_or_first()
        {
            families.insert(name.chars().collect::<String>());
        }
    }
    for family in ["Inter", "JetBrains Mono", "Symbols Nerd Font Mono"] {
        assert!(families.contains(family), "{family} in {families:?}");
    }
}
