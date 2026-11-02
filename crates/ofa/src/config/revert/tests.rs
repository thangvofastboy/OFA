use super::*;
use core::prelude::v1::test;

#[test]
fn a_write_is_undone_while_the_file_is_as_it_left_it() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("config-gpui.local.toml");
    fs::write(&path, "# mine\nsmooth_scroll = true\n")?;
    let revert = Config::save_preference_revertible_path(Preference::SmoothScroll(false), &path)?;
    assert!(fs::read_to_string(&path)?.contains("smooth_scroll = false"));
    revert.apply()?;
    assert_eq!(fs::read_to_string(&path)?, "# mine\nsmooth_scroll = true\n");
    Ok(())
}

#[test]
fn an_edit_made_since_is_never_undone_over() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("config-gpui.local.toml");
    let revert = Config::save_preference_revertible_path(Preference::SmoothScroll(false), &path)?;
    fs::write(&path, "theme = \"Nord\"\n")?;
    let refused = revert.apply();
    assert!(matches!(
        refused,
        Err(crate::Error::SettingsRevert(Error::Stale))
    ));
    assert_eq!(fs::read_to_string(&path)?, "theme = \"Nord\"\n");
    Ok(())
}
