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

#[test]
fn every_saas_look_is_offered_and_every_offered_saas_name_has_a_look() {
    let looks: Vec<&str> = theme::saas_names().collect();
    for name in &looks {
        assert!(Theme::BUILTIN_NAMES.contains(name), "{name} is not offered");
    }
    for name in Theme::BUILTIN_NAMES
        .iter()
        .filter(|name| name.starts_with("SaaS "))
    {
        assert!(looks.contains(name), "{name} has no look");
    }
}
