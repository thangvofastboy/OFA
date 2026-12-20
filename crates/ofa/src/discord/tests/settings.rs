use crate::discord::{Error, Settings};

const USER: &str = "222222222222222222";

#[test]
fn users_are_digit_ids_without_duplicates() {
    let mut settings = Settings::default();
    settings.allow(USER).unwrap();
    settings.allow(USER).unwrap();
    assert_eq!(settings.allowed_users, [USER]);
    for bad in ["", "abc", "12", "../x", "2222222222222222a"] {
        assert!(
            matches!(settings.allow(bad), Err(Error::InvalidUser)),
            "{bad}"
        );
    }
    settings.disallow(USER);
    assert!(!settings.allows(USER));
}

#[test]
fn settings_round_trip_through_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ofa-discord.toml");
    assert_eq!(Settings::load(&path).unwrap(), Settings::default());
    let mut settings = Settings {
        enabled: true,
        ..Settings::default()
    };
    settings.allow(USER).unwrap();
    settings.save(&path).unwrap();
    assert_eq!(Settings::load(&path).unwrap(), settings);
}

#[test]
fn a_bad_file_is_refused_not_guessed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ofa-discord.toml");
    std::fs::write(&path, "enabled = true\ntoken = \"x\"\n").unwrap();
    assert!(matches!(
        Settings::load(&path),
        Err(Error::SettingsParse(_))
    ));
    std::fs::write(&path, "allowed_users = [\"nope\"]\n").unwrap();
    assert!(matches!(Settings::load(&path), Err(Error::InvalidUser)));
    let many: Vec<String> = (0..33).map(|n| format!("{:018}", n + 1)).collect();
    std::fs::write(&path, format!("allowed_users = {many:?}\n")).unwrap();
    assert!(matches!(
        Settings::load(&path),
        Err(Error::TooManyUsers { .. })
    ));
}

#[cfg(unix)]
#[test]
fn a_save_writes_through_a_symlinked_file() {
    let dir = tempfile::tempdir().unwrap();
    let real = dir.path().join("dotfiles-ofa-discord.toml");
    std::fs::write(&real, "").unwrap();
    let link = dir.path().join("ofa-discord.toml");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    let settings = Settings {
        enabled: true,
        ..Settings::default()
    };
    settings.save(&link).unwrap();
    assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
    assert_eq!(Settings::load(&real).unwrap(), settings);
}
