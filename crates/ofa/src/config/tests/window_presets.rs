use super::*;
use crate::config::window_presets::WindowPreset;

#[test]
fn defaults_are_the_standard_preset() {
    let config = Config::default();
    assert!(WindowPreset::Standard.matches(&config));
    assert!(!WindowPreset::Focus.matches(&config));
}

#[test]
fn each_preset_writes_what_it_then_matches() -> anyhow::Result<()> {
    let directory = tempfile::tempdir()?;
    let path = directory.path().join("local.toml");
    for &preset in WindowPreset::ALL {
        for edit in preset.preferences() {
            Config::save_preference_path(edit, &path)?;
        }
        let config = Config::parse(&fs::read_to_string(&path)?)?;
        for &other in WindowPreset::ALL {
            assert_eq!(
                other.matches(&config),
                other == preset,
                "{preset:?} {other:?}"
            );
        }
    }
    Ok(())
}
