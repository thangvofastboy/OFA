use super::*;

#[test]
fn an_invalid_key_is_refused_before_the_keyring_is_touched() {
    assert!(matches!(save("bad key"), Err(Error::Invalid)));
    assert!(matches!(save(""), Err(Error::Invalid)));
}

#[test]
fn keyring_failures_keep_their_source_and_name_the_fallback() {
    let error = unavailable(crate::Error::CredentialPolicy);
    assert_eq!(
        error.to_string(),
        "the system keyring is unavailable; set LINEAR_API_KEY instead"
    );
    assert!(std::error::Error::source(&error).is_some());
}

/// Needs an unlocked Secret Service on the session bus. Run it in an isolated
/// session, for example `dbus-run-session` with an unlocked
/// `gnome-keyring-daemon`, so the user's own keyring is never written.
#[test]
#[ignore = "requires a running Secret Service"]
fn saves_loads_and_clears_a_live_key() -> Result<(), Error> {
    clear()?;
    assert_eq!(load()?.map(|key| key.expose_secret().to_owned()), None);
    save("lin_api_fixture_key")?;
    assert_eq!(
        load()?.map(|key| key.expose_secret().to_owned()),
        Some("lin_api_fixture_key".to_owned())
    );
    clear()?;
    assert_eq!(load()?.map(|key| key.expose_secret().to_owned()), None);
    Ok(())
}
