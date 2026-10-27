use super::*;
use crate::config::preferences::Preference;

#[test]
fn code_switches_default_to_language_servers_only_and_save_back() -> anyhow::Result<()> {
    let code = Config::parse("")?.code;
    assert!(code.language_servers);
    assert!(!code.format_on_save && !code.auto_save);
    let set = Config::parse(
        "[code]\nformat_on_save = true\nauto_save = true\nlanguage_servers = false\n",
    )?;
    assert!(set.code.format_on_save && set.code.auto_save && !set.code.language_servers);
    assert!(
        Config::parse("[code]\nsave_on_blur = true\n").is_err(),
        "unknown keys are refused"
    );

    let dir = tempfile::tempdir()?;
    let path = dir.path().join("config-gpui.toml");
    for &switch in CodeSwitch::ALL {
        let before =
            switch.of(&Config::parse(&fs::read_to_string(&path).unwrap_or_default())?.code);
        Config::save_preference_path(Preference::Code(switch, !before), &path)?;
        let after = Config::parse(&fs::read_to_string(&path)?)?.code;
        assert_eq!(switch.of(&after), !before, "{}", switch.key());
    }
    Ok(())
}
