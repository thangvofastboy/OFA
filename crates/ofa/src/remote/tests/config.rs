use super::*;
use crate::remote::config::{Parse, Settings, permitted};
use std::net::IpAddr;

fn parse(text: &str) -> std::result::Result<Settings, Parse> {
    Settings::parse(text)
}

/// The refusal of a well-formed file with a bad value.
fn invalid(text: &str) -> Option<Error> {
    match parse(text) {
        Err(Parse::Invalid(error)) => Some(*error),
        _ => None,
    }
}

#[test]
fn the_defaults_are_off_and_local() {
    let settings = parse("").unwrap();
    assert_eq!(settings, Settings::default());
    assert!(!settings.enabled && !settings.allow_approve);
    assert_eq!(settings.address().to_string(), "127.0.0.1:7878");
}

#[test]
fn only_this_machine_private_networks_and_tailscale_may_be_bound() {
    for ok in [
        "127.0.0.1",
        "10.1.2.3",
        "172.16.0.9",
        "172.31.255.1",
        "192.168.1.20",
        "169.254.3.4",
        "100.64.0.1",
        "100.127.255.254",
        "::1",
        "fd7a:115c:a1e0::1",
        "fc00::1",
        "fe80::1",
    ] {
        let ip: IpAddr = ok.parse().unwrap();
        assert!(permitted(ip), "{ok}");
        assert!(parse(&format!("bind = \"{ok}\"")).is_ok(), "{ok}");
    }
    for bad in [
        "0.0.0.0",
        "::",
        "8.8.8.8",
        "100.63.255.255",
        "100.128.0.1",
        "172.32.0.1",
        "192.169.0.1",
        "2001:db8::1",
        "fec0::1",
    ] {
        let ip: IpAddr = bad.parse().unwrap();
        assert!(!permitted(ip), "{bad}");
        assert!(
            matches!(
                invalid(&format!("bind = \"{bad}\"")),
                Some(Error::PublicBind { .. })
            ),
            "{bad}"
        );
    }
}

#[test]
fn unknown_keys_bad_ports_and_bad_host_names_are_refused() {
    assert!(matches!(parse("speed = 1"), Err(Parse::Toml(_))));
    assert!(matches!(parse("port = 70000"), Err(Parse::Toml(_))));
    assert!(matches!(invalid("port = 0"), Some(Error::ZeroPort)));
    for bad in ["a b", "-x", "x/y", "", "é.example"] {
        assert!(
            matches!(
                invalid(&format!("allowed_hosts = [{bad:?}]")),
                Some(Error::BadHost { .. })
            ),
            "{bad:?}"
        );
    }
    let many: Vec<String> = (0..9).map(|i| format!("\"h{i}.ts.net\"")).collect();
    assert!(parse(&format!("allowed_hosts = [{}]", many.join(","))).is_err());
    assert!(parse("allowed_hosts = [\"mac.tail1234.ts.net\"]").is_ok());
}

#[test]
fn a_missing_file_is_off_and_a_bad_one_names_its_path() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(crate::remote::config::FILE);
    assert_eq!(Settings::load(&path).unwrap(), Settings::default());
    std::fs::write(
        &path,
        "enabled = true\nbind = \"10.0.0.5\"\nport = 9000\nallow_approve = true\n",
    )
    .unwrap();
    let settings = Settings::load(&path).unwrap();
    assert!(settings.enabled && settings.allow_approve);
    assert_eq!(settings.address().to_string(), "10.0.0.5:9000");
    std::fs::write(&path, "bind = \"1.2.3.4\"").unwrap();
    assert!(matches!(
        Settings::load(&path),
        Err(Error::PublicBind { .. })
    ));
    std::fs::write(&path, "enabled = [").unwrap();
    assert!(matches!(
        Settings::load(&path),
        Err(Error::ConfigParse { path: found, .. }) if found == path
    ));
}
