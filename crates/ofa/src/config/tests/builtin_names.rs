use super::*;

#[test]
fn every_builtin_name_is_unique_loads_and_is_plain_ascii() {
    let mut seen = std::collections::HashSet::new();
    for name in Theme::BUILTIN_NAMES {
        assert!(seen.insert(*name), "{name} is listed twice");
        assert!(name.is_ascii(), "{name} must be safe in config files");
        assert!(Theme::builtin(name).is_some(), "{name} does not load");
    }
}

#[test]
fn the_added_builtins_have_distinct_backgrounds() {
    let backgrounds: std::collections::HashSet<u32> = Theme::BUILTIN_NAMES
        .iter()
        .filter_map(|name| Theme::builtin(name))
        .map(|theme| theme.background)
        .collect();
    assert_eq!(backgrounds.len(), Theme::BUILTIN_NAMES.len());
}
