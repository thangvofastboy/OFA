use super::*;
use crate::config::preferences::Preference;

/// Settings > General writes `hide_menu_bar` at the top level, keeping the
/// file's other keys and comments, and a file without it keeps the bar.
#[test]
fn hide_menu_bar_saves_in_place_and_defaults_to_shown() -> anyhow::Result<()> {
    let temp = TempDirectory::new()?;
    let path = temp.0.join("config.toml");
    fs::write(&path, "theme = 'Nord' # keep\n")?;
    assert!(!Config::parse(&fs::read_to_string(&path)?)?.hide_menu_bar);

    Config::save_preference_path(Preference::HideMenuBar(true), &path)?;
    let text = fs::read_to_string(&path)?;
    assert!(text.contains("# keep"));
    assert!(Config::parse(&text)?.hide_menu_bar);

    Config::save_preference_path(Preference::HideMenuBar(false), &path)?;
    assert!(!Config::parse(&fs::read_to_string(&path)?)?.hide_menu_bar);
    Ok(())
}
