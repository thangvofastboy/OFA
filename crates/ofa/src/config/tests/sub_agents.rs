use super::*;
use crate::config::preferences::Preference;

#[test]
fn sub_agents_show_unless_turned_off() -> anyhow::Result<()> {
    assert!(Config::default().show_sub_agents);
    assert!(Config::parse("")?.show_sub_agents);
    assert!(Config::parse(DEFAULT_CONFIG)?.show_sub_agents);
    let off = Config::parse("show_sub_agents = false")?;
    assert!(!off.show_sub_agents);
    // `ofa config set` refuses a key the settings do not know.
    assert!(off.unknown_keys.is_empty());
    Ok(())
}

#[test]
fn the_sub_agents_preference_writes_its_key() -> anyhow::Result<()> {
    let temp = TempDirectory::new()?;
    let path = temp.0.join("config.toml");
    fs::write(&path, "theme = 'Nord' # keep\n")?;
    Config::save_preference_path(Preference::ShowSubAgents(false), &path)?;
    let text = fs::read_to_string(&path)?;
    assert!(text.contains("theme = 'Nord' # keep"));
    assert!(!Config::parse(&text)?.show_sub_agents);
    Config::save_preference_path(Preference::ShowSubAgents(true), &path)?;
    assert!(Config::parse(&fs::read_to_string(&path)?)?.show_sub_agents);
    Ok(())
}
