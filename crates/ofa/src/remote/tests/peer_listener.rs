//! A peer port that cannot be opened leaves the phone listener serving and
//! says why, in the app and in `ofa remote status`; a phone port that cannot
//! be opened fails the start.
use crate::remote::{
    config::Settings,
    http::Listener,
    peer_consent::{BindFailure, PeerListener},
    pump::bind_all,
    report::Report,
};
use std::net::{SocketAddr, TcpListener};

fn any_port() -> SocketAddr {
    "127.0.0.1:0".parse().unwrap()
}

#[test]
fn a_taken_peer_port_leaves_the_phone_listener_bound_and_says_why() {
    let squatter = TcpListener::bind(any_port()).unwrap();
    let taken = squatter.local_addr().unwrap();
    let (bound, peer) =
        bind_all(vec![(any_port(), Listener::Main), (taken, Listener::Peer)]).unwrap();
    let tags: Vec<Listener> = bound.iter().map(|(_, _, tag)| *tag).collect();
    assert_eq!(tags, [Listener::Main]);
    assert_eq!(
        peer,
        PeerListener::Failed {
            address: taken,
            reason: BindFailure::InUse
        }
    );
}

#[test]
fn a_free_peer_port_serves_and_none_asked_for_is_off() {
    let (bound, peer) = bind_all(vec![
        (any_port(), Listener::Main),
        (any_port(), Listener::Peer),
    ])
    .unwrap();
    assert_eq!(bound.len(), 2);
    assert!(matches!(peer, PeerListener::Serving { .. }));
    let (_, off) = bind_all(vec![(any_port(), Listener::Main)]).unwrap();
    assert_eq!(off, PeerListener::Off);
}

#[test]
fn a_taken_phone_port_fails_the_start() {
    let squatter = TcpListener::bind(any_port()).unwrap();
    let taken = squatter.local_addr().unwrap();
    assert!(bind_all(vec![(taken, Listener::Main), (any_port(), Listener::Peer)]).is_err());
}

#[test]
fn the_peer_listener_state_reads_plainly_and_travels_as_json() {
    let address: SocketAddr = "127.0.0.1:17880".parse().unwrap();
    let failed = PeerListener::Failed {
        address,
        reason: BindFailure::InUse,
    };
    assert_eq!(
        failed.describe(),
        "Peer listener not serving: port 17880 is in use"
    );
    assert_eq!(
        PeerListener::Serving { address }.describe(),
        "Peer listener serving on 127.0.0.1:17880"
    );
    assert_eq!(failed.serving(), None);
    assert_eq!(PeerListener::Serving { address }.serving(), Some(address));
    let json = serde_json::to_value(failed).unwrap();
    assert_eq!(json["state"], "failed");
    assert_eq!(json["reason"], "in_use");
    assert_eq!(
        serde_json::from_value::<PeerListener>(json).unwrap(),
        failed
    );
}

#[test]
fn remote_status_says_whether_the_running_app_serves_the_peer_listener() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ofa-remote.toml");
    std::fs::write(&path, "enabled = true\npeer_link = true\n").unwrap();
    let mut report = Report::from(Some(&path), Some(dir.path().to_owned()));
    assert_eq!(report.peer_listener, None, "files alone cannot say");
    report.peer_listener = Some(PeerListener::Failed {
        address: Settings::default().peer_address().unwrap(),
        reason: BindFailure::InUse,
    });
    let text = report.describe();
    assert!(text.contains("Peer listener not serving: port"), "{text}");
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["peer_listener"]["state"], "failed");
}

#[test]
fn the_app_reports_off_unless_the_link_really_waits_for_its_confirmation() {
    use crate::remote::peer_consent::state;
    let on = Settings::parse("enabled = true\npeer_link = true\n").unwrap();
    let link_off = Settings::parse("enabled = true\n").unwrap();
    let remote_off = Settings::parse("peer_link = true\n").unwrap();
    let address = on.peer_address().unwrap();
    let serving = PeerListener::Serving { address };
    assert_eq!(
        state(&on, false, Some(PeerListener::Off)),
        PeerListener::Unconfirmed
    );
    assert_eq!(state(&on, true, Some(serving)), serving);
    assert_eq!(
        state(&link_off, false, Some(PeerListener::Off)),
        PeerListener::Off
    );
    assert_eq!(state(&remote_off, false, None), PeerListener::Off);
    // Not running, though enabled and confirmed: off, not waiting.
    assert_eq!(state(&on, true, None), PeerListener::Off);
    assert_eq!(PeerListener::Off.describe(), "Peer listener off");
    assert_eq!(
        PeerListener::Unconfirmed.describe(),
        "Peer listener waits for its confirmation in Settings on this computer"
    );
}

#[test]
fn only_a_failed_peer_listener_can_be_retried() {
    let address: SocketAddr = "127.0.0.1:17880".parse().unwrap();
    assert!(
        PeerListener::Failed {
            address,
            reason: BindFailure::InUse
        }
        .retryable()
    );
    for state in [
        PeerListener::Off,
        PeerListener::Unconfirmed,
        PeerListener::Serving { address },
    ] {
        assert!(!state.retryable(), "{state:?}");
    }
}

#[test]
fn remote_status_says_off_or_waiting_as_the_running_app_reports() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ofa-remote.toml");
    std::fs::write(&path, "enabled = true\npeer_link = true\n").unwrap();
    let mut report = Report::from(Some(&path), Some(dir.path().to_owned()));
    report.peer_listener = Some(PeerListener::Unconfirmed);
    assert!(report.describe().contains("waits for its confirmation"));
    report.peer_listener = Some(PeerListener::Off);
    let text = report.describe();
    assert!(text.contains("Peer listener off"), "{text}");
    assert!(!text.contains("once confirmed"), "{text}");
}
