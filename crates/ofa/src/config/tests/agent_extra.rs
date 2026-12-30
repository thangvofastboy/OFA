use super::*;
use crate::config::preferences::Preference;

#[test]
fn agent_branches_and_session_titles_stay_off_until_turned_on() -> anyhow::Result<()> {
    for config in [
        Config::default(),
        Config::parse("")?,
        Config::parse(DEFAULT_CONFIG)?,
    ] {
        assert!(!config.show_agent_branches);
        assert!(!config.show_agent_session_titles);
    }
    let branches = Config::parse("show_agent_branches = true")?;
    assert!(branches.show_agent_branches && !branches.show_agent_session_titles);
    let titles = Config::parse("show_agent_session_titles = true")?;
    assert!(!titles.show_agent_branches && titles.show_agent_session_titles);
    assert!(branches.unknown_keys.is_empty() && titles.unknown_keys.is_empty());
    Ok(())
}

#[test]
fn the_agent_extra_preferences_write_their_keys() -> anyhow::Result<()> {
    let temp = TempDirectory::new()?;
    let path = temp.0.join("config.toml");
    fs::write(&path, "theme = 'Nord' # keep\n")?;
    for value in [true, false] {
        Config::save_preference_path(Preference::ShowAgentBranches(value), &path)?;
        let before = Config::parse(&fs::read_to_string(&path)?)?;
        assert_eq!(before.show_agent_branches, value);
        assert_ne!(before.show_agent_session_titles, value);
        Config::save_preference_path(Preference::ShowAgentSessionTitles(value), &path)?;
        let text = fs::read_to_string(&path)?;
        assert!(text.contains("theme = 'Nord' # keep"));
        let config = Config::parse(&text)?;
        assert_eq!(config.show_agent_branches, value);
        assert_eq!(config.show_agent_session_titles, value);
    }
    Ok(())
}
