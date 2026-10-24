use super::*;

#[test]
fn kitty_graphics_defaults_on_and_ignores_invalid_values() -> anyhow::Result<()> {
    assert!(parsed("")?.kitty_graphics);
    assert!(!parsed("[terminal]\nkitty_graphics = false")?.kitty_graphics);
    // Like Herdr, a value this build cannot read keeps graphics on.
    assert!(parsed("[terminal]\nkitty_graphics = 'no'")?.kitty_graphics);
    Ok(())
}

#[cfg(unix)]
#[test]
fn kitty_graphics_edit_keeps_sibling_keys_and_comments() -> anyhow::Result<()> {
    let temp = crate::test_tempdir::private_tempdir()?;
    let path = temp.path().join("config.toml");
    fs::write(
        &path,
        "# mine\n[terminal] # outer\nkitty_graphics = true # on\n",
    )?;
    let settings = Settings::load_path(path.clone())?.save(Edit::KittyGraphics(false))?;
    assert!(!settings.kitty_graphics);
    assert_eq!(
        fs::read_to_string(&path)?,
        "# mine\n[terminal] # outer\nkitty_graphics = false # on\n"
    );
    Ok(())
}
