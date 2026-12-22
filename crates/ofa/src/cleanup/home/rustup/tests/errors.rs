//! Each way rustup's settings fail to read is its own variant.
use super::*;

fn kept_from(settings: &[u8]) -> Result<Kept, Error> {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    fs::write(temp.path().join("settings.toml"), settings).unwrap();
    kept(temp.path())
}

#[test]
fn each_unreadable_setting_has_its_own_variant() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    assert!(matches!(kept(temp.path()), Err(Error::Read(_))));
    assert!(matches!(kept_from(b"= x"), Err(Error::Parse(_))));
    assert!(matches!(kept_from(b"x = 1\n"), Err(Error::NoDefault)));
    assert!(matches!(
        kept_from(b"default_toolchain = \"stable\"\noverrides = 1\n"),
        Err(Error::Override)
    ));
    assert!(matches!(
        kept_from(b"default_toolchain = \"stable\"\n[overrides]\n\"/w\" = 1\n"),
        Err(Error::Override)
    ));
    let long = vec![b'#'; usize::try_from(MAX_SETTINGS).unwrap() + 1];
    assert!(matches!(kept_from(&long), Err(Error::TooLarge)));
}
