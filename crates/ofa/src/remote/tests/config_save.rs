//! Settings writes `ofa-remote.toml`: what it saves reads back, and the rest
//! of the file is kept.
use crate::remote::{Error, config::Settings};

#[test]
fn a_saved_file_reads_back_and_keeps_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested").join("ofa-remote.toml");
    assert_eq!(Settings::load(&path).unwrap(), Settings::default());

    let mut settings = Settings::default();
    settings.save(&path).unwrap();
    assert_eq!(Settings::load(&path).unwrap(), settings);

    std::fs::write(
        &path,
        "# my phone\nallowed_hosts = [\"mac.tail1234.ts.net\"]\nenabled = false\n",
    )
    .unwrap();
    settings = Settings::load(&path).unwrap();
    settings.enabled = true;
    settings.allow_approve = true;
    settings.bind = "100.101.102.103".parse().unwrap();
    settings.port = 9090;
    settings.save(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("# my phone"), "{text}");
    let read = Settings::load(&path).unwrap();
    assert_eq!(read, settings);
    assert_eq!(read.allowed_hosts, ["mac.tail1234.ts.net"]);
    assert_eq!(read.address().to_string(), "100.101.102.103:9090");
}

#[test]
fn a_public_address_or_port_zero_is_never_written() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ofa-remote.toml");
    let public = Settings {
        bind: "8.8.8.8".parse().unwrap(),
        ..Settings::default()
    };
    assert!(matches!(public.save(&path), Err(Error::PublicBind { .. })));
    let zero = Settings {
        port: 0,
        ..Settings::default()
    };
    assert!(matches!(zero.save(&path), Err(Error::ZeroPort)));
    assert!(!path.exists());
}

#[test]
fn a_file_that_is_not_toml_is_not_replaced() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ofa-remote.toml");
    std::fs::write(&path, "enabled = [").unwrap();
    assert!(matches!(
        Settings::default().save(&path),
        Err(Error::ConfigEdit { .. })
    ));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "enabled = [");
}
