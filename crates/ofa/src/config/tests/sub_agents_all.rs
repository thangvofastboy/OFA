use super::*;
use crate::config::preferences::Preference;

#[test]
fn every_agents_sub_agents_show_expanded_unless_turned_off() -> anyhow::Result<()> {
    for config in [
        Config::default(),
        Config::parse("")?,
        Config::parse(DEFAULT_CONFIG)?,
    ] {
        assert!(config.show_sub_agents_all);
        assert!(config.show_sub_agents_expanded);
    }
    let all = Config::parse("show_sub_agents_all = false")?;
    assert!(!all.show_sub_agents_all && all.show_sub_agents_expanded);
    let expanded = Config::parse("show_sub_agents_expanded = false")?;
    assert!(expanded.show_sub_agents_all && !expanded.show_sub_agents_expanded);
    assert!(all.unknown_keys.is_empty() && expanded.unknown_keys.is_empty());
    Ok(())
}

#[test]
fn the_preferences_write_their_keys() -> anyhow::Result<()> {
    let temp = TempDirectory::new()?;
    let path = temp.0.join("config.toml");
    fs::write(&path, "theme = 'Nord' # keep\n")?;
    for value in [false, true] {
        Config::save_preference_path(Preference::ShowSubAgentsAll(value), &path)?;
        let before = Config::parse(&fs::read_to_string(&path)?)?;
        assert_ne!(before.show_sub_agents_expanded, value);
        Config::save_preference_path(Preference::ShowSubAgentsExpanded(value), &path)?;
        let text = fs::read_to_string(&path)?;
        assert!(text.contains("theme = 'Nord' # keep"));
        let config = Config::parse(&text)?;
        assert_eq!(config.show_sub_agents_all, value);
        assert_eq!(config.show_sub_agents_expanded, value);
    }
    Ok(())
}
