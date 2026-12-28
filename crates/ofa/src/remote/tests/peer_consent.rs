//! `peer_link` follows the automatic clean up's consent pattern: the config
//! key alone opens nothing, the Settings dialog's confirmation is kept in the
//! state file, and any turn-off clears it.
use crate::remote::{
    Error,
    config::Settings,
    peer_consent::{self, PeerError},
};
use std::net::SocketAddr;

fn linked() -> Settings {
    Settings {
        enabled: true,
        peer_link: true,
        ..Settings::default()
    }
}

fn loopback(port: u16) -> SocketAddr {
    SocketAddr::from(([127, 0, 0, 1], port))
}

#[test]
fn a_config_edit_without_the_confirmation_opens_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let settings = linked();
    assert!(!peer_consent::confirmed(dir.path()));
    let confirmed = peer_consent::reconcile(&settings, dir.path());
    assert!(!confirmed);
    assert_eq!(peer_consent::serving(&settings, confirmed), None);
}

#[test]
fn a_confirmed_peer_link_serves_loopback_on_the_next_port_or_peer_port() {
    let dir = tempfile::tempdir().unwrap();
    peer_consent::set_confirmed(dir.path(), true).unwrap();
    assert!(peer_consent::confirmed(dir.path()));
    let settings = linked();
    assert!(peer_consent::reconcile(&settings, dir.path()));
    assert_eq!(
        peer_consent::serving(&settings, true),
        Some(loopback(settings.port + 1))
    );
    let chosen = Settings {
        peer_port: Some(9100),
        ..linked()
    };
    assert_eq!(peer_consent::serving(&chosen, true), Some(loopback(9100)));
    let remote_off = Settings {
        enabled: false,
        ..linked()
    };
    assert_eq!(peer_consent::serving(&remote_off, true), None);
}

#[test]
fn turning_peer_link_off_clears_the_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    peer_consent::set_confirmed(dir.path(), true).unwrap();
    let off = Settings {
        peer_link: false,
        ..linked()
    };
    assert!(!peer_consent::reconcile(&off, dir.path()));
    assert!(!peer_consent::confirmed(dir.path()));
    // Turning it on again needs the dialog again.
    assert!(!peer_consent::reconcile(&linked(), dir.path()));
}

#[test]
fn a_damaged_confirmation_file_is_no_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("remote-peer.json"), b"{not json").unwrap();
    assert!(!peer_consent::confirmed(dir.path()));
    std::fs::write(
        dir.path().join("remote-peer.json"),
        b"{\"confirmed\":\"yes\"}",
    )
    .unwrap();
    assert!(!peer_consent::confirmed(dir.path()));
}

#[test]
fn the_last_port_needs_peer_port_and_peer_port_must_be_another_port() {
    let at_end = "enabled = true\nport = 65535\npeer_link = true\n";
    assert!(matches!(
        Settings::parse(at_end),
        Err(crate::remote::config::Parse::Invalid(error)) if matches!(*error, Error::Peer(PeerError::Overflow))
    ));
    let chosen = Settings::parse(&format!("{at_end}peer_port = 9100\n")).unwrap();
    assert_eq!(chosen.peer_address(), Some(loopback(9100)));
    // Off, the last port is fine and has no peer address.
    let unlinked = Settings::parse("enabled = true\nport = 65535\n").unwrap();
    assert_eq!(unlinked.peer_address(), None);
    let invalid = |text| match Settings::parse(text) {
        Err(crate::remote::config::Parse::Invalid(error)) => *error,
        parsed => panic!("{text}: {parsed:?}"),
    };
    assert!(matches!(
        invalid("port = 9000\npeer_port = 9000\n"),
        Error::Peer(PeerError::SameAsPort)
    ));
    assert!(matches!(
        invalid("peer_port = 0\n"),
        Error::Peer(PeerError::Zero)
    ));
}

#[test]
fn saving_writes_the_peer_keys_only_once_they_are_set() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ofa-remote.toml");
    Settings::default().save(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    // An older OFA refuses unknown keys, so an unused feature writes none.
    assert!(!text.contains("peer_"), "{text}");
    let linked = Settings {
        peer_port: Some(9100),
        ..linked()
    };
    linked.save(&path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("peer_link = true"), "{text}");
    assert!(text.contains("peer_port = 9100"), "{text}");
    assert_eq!(Settings::load(&path).unwrap(), linked);
    // Turned off, the key that exists is kept and says so.
    let off = Settings {
        peer_link: false,
        ..linked
    };
    off.save(&path).unwrap();
    assert_eq!(Settings::load(&path).unwrap(), off);
}
