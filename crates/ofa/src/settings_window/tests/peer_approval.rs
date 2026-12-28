//! Approving a paired computer shows first what is known of it: how it
//! paired, when, when its code was issued, and the SSH client it reported,
//! labelled as reported.
use crate::remote::{Listener, Store};
use crate::settings_window::pages::remote::approval_summary;
use std::time::Instant;

#[test]
fn an_ssh_paired_computer_is_summed_up_before_approval() {
    let store = Store::open(None);
    let now = Instant::now();
    let reported = "192.0.2.7".parse().ok();
    let code = store.begin_ssh_pairing(now, 1_000, reported).unwrap();
    let (_, device) = store
        .redeem_on(&code.digits, "Laptop", now, 1_030, Listener::Peer)
        .unwrap();
    let text = approval_summary(&device, |secs| format!("t{secs}"));
    for part in ["computer", "SSH", "t1030", "t1000", "192.0.2.7", "reported"] {
        assert!(text.contains(part), "{part}: {text}");
    }
}

#[test]
fn a_screen_paired_computer_says_so_and_claims_no_client() {
    let store = Store::open(None);
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let (_, device) = store
        .redeem_on(&code.digits, "Desk", now, 2_000, Listener::Peer)
        .unwrap();
    let text = approval_summary(&device, |secs| format!("t{secs}"));
    assert!(text.contains("screen") && text.contains("t2000"), "{text}");
    assert!(!text.contains("SSH client"), "{text}");
}

#[test]
fn the_peer_link_row_says_off_waiting_serving_or_why_not() {
    use crate::remote::{BindFailure, PeerListener};
    use crate::settings_window::pages::remote::peer_state;
    let address = "127.0.0.1:17880".parse().unwrap();
    assert_eq!(peer_state(PeerListener::Off), "It is off.");
    assert_eq!(
        peer_state(PeerListener::Unconfirmed),
        "It waits for your confirmation."
    );
    assert_eq!(
        peer_state(PeerListener::Serving { address }),
        "It is serving."
    );
    assert_eq!(
        peer_state(PeerListener::Failed {
            address,
            reason: BindFailure::InUse
        }),
        "It is not serving: port 17880 is in use."
    );
}
