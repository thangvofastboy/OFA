use super::*;

#[test]
fn default_shell_reads_empty_when_unset_or_invalid() -> anyhow::Result<()> {
    assert_eq!(parsed("")?.default_shell, "");
    assert_eq!(
        parsed("[terminal]\ndefault_shell = '/usr/bin/fish'")?.default_shell,
        "/usr/bin/fish"
    );
    assert_eq!(parsed("[terminal]\ndefault_shell = 3")?.default_shell, "");
    Ok(())
}

#[cfg(unix)]
#[test]
fn default_shell_edit_keeps_siblings_and_refuses_control_characters() -> anyhow::Result<()> {
    let temp = crate::test_tempdir::private_tempdir()?;
    let path = temp.path().join("config.toml");
    fs::write(&path, "[terminal] # outer\nkitty_graphics = true\n")?;
    let settings =
        Settings::load_path(path.clone())?.save(Edit::DefaultShell(" /bin/zsh ".into()))?;
    assert_eq!(settings.default_shell, "/bin/zsh");
    assert_eq!(
        fs::read_to_string(&path)?,
        "[terminal] # outer\nkitty_graphics = true\ndefault_shell = \"/bin/zsh\"\n"
    );
    let Err(error) = settings.save(Edit::DefaultShell("zsh\nrm".into())) else {
        anyhow::bail!("a newline is refused");
    };
    let mut source: Option<&(dyn std::error::Error + 'static)> = Some(&error);
    let mut found = false;
    while let Some(error) = source {
        found |= matches!(error.downcast_ref::<Error>(), Some(Error::DefaultShell));
        source = error.source();
    }
    assert!(found, "{error:?}");
    Ok(())
}
