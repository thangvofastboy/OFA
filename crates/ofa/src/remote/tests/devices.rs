use super::*;
use crate::remote::devices::{MAX_DEVICES, Store, same};
use std::time::{Duration, Instant};

fn store() -> (Store, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    (Store::open(Some(dir.path().to_owned())), dir)
}

#[test]
fn a_right_code_pairs_once_and_the_token_is_not_stored() {
    let (store, dir) = store();
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    assert_eq!(code.digits.len(), 6);
    assert!(code.digits.bytes().all(|b| b.is_ascii_digit()));
    let (token, device) = store
        .redeem(&code.digits, "  My\tphone  ", now, 1_700_000_000)
        .unwrap();
    assert_eq!(token.len(), 64);
    assert_eq!(device.name, "Myphone");
    assert_eq!(store.authenticate(&token, now, None).unwrap().id, device.id);
    assert!(
        store
            .authenticate("0".repeat(64).as_str(), now, None)
            .is_none()
    );
    // The code works once.
    assert!(matches!(
        store.redeem(&code.digits, "again", now, 1),
        Err(Error::NotPaired)
    ));
    store.save().unwrap();
    let file = std::fs::read_to_string(dir.path().join("remote-devices.json")).unwrap();
    assert!(
        !file.contains(&token),
        "the token itself must never be written"
    );
    assert!(file.contains(&device.id));
    // A new store reads the same phone back and still accepts its token.
    let again = Store::open(Some(dir.path().to_owned()));
    assert_eq!(
        again.authenticate(&token, now, None).unwrap().name,
        "Myphone"
    );
}

#[test]
fn a_code_expires_and_five_wrong_tries_end_it() {
    let (store, _dir) = store();
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    assert!(store.code(now + Duration::from_secs(119)).is_some());
    assert!(matches!(
        store.redeem(&code.digits, "p", now + Duration::from_secs(120), 1),
        Err(Error::NotPaired)
    ));
    assert!(store.code(now).is_none(), "an expired code is gone");

    let code = store.begin_pairing(now).unwrap();
    let wrong = if code.digits == "000000" {
        "000001"
    } else {
        "000000"
    };
    for _ in 0..5 {
        assert!(matches!(
            store.redeem(wrong, "p", now, 1),
            Err(Error::NotPaired)
        ));
    }
    // The right code no longer works: the pairing was closed.
    assert!(matches!(
        store.redeem(&code.digits, "p", now, 1),
        Err(Error::NotPaired)
    ));
    assert!(store.devices().is_empty());
}

#[test]
fn a_new_code_replaces_the_old_one() {
    let (store, _dir) = store();
    let now = Instant::now();
    let first = store.begin_pairing(now).unwrap();
    let mut second = store.begin_pairing(now).unwrap();
    while second.digits == first.digits {
        second = store.begin_pairing(now).unwrap();
    }
    assert!(store.redeem(&first.digits, "p", now, 1).is_err());
}

#[test]
fn devices_are_limited_and_can_be_removed() {
    let (store, _dir) = store();
    let now = Instant::now();
    let mut tokens = Vec::new();
    for _ in 0..MAX_DEVICES {
        let code = store.begin_pairing(now).unwrap();
        tokens.push(store.redeem(&code.digits, "p", now, 1).unwrap());
    }
    let code = store.begin_pairing(now).unwrap();
    assert!(matches!(
        store.redeem(&code.digits, "p", now, 1),
        Err(Error::DeviceLimit { limit: MAX_DEVICES })
    ));
    let (token, device) = tokens.remove(0);
    assert!(store.revoke(&device.id));
    assert!(!store.revoke(&device.id));
    assert!(store.authenticate(&token, now, None).is_none());
    assert_eq!(store.revoke_all(), MAX_DEVICES - 1);
    assert!(store.devices().is_empty());
}

#[test]
fn comparison_checks_every_byte_and_the_length() {
    assert!(same(b"abc", b"abc"));
    assert!(!same(b"abc", b"abd"));
    assert!(!same(b"abc", b"abcd"));
    assert!(same(b"", b""));
}

#[test]
fn a_store_without_a_directory_cannot_save_and_hides_its_secrets_in_debug() {
    let store = Store::open(None);
    assert!(matches!(store.save(), Err(Error::NoStateDirectory)));
    let code = store.begin_pairing(Instant::now()).unwrap();
    assert!(!format!("{store:?}").contains(&code.digits));
}

#[test]
fn a_damaged_file_holds_no_devices() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("remote-devices.json"), "{ not json").unwrap();
    assert!(
        Store::open(Some(dir.path().to_owned()))
            .devices()
            .is_empty()
    );
}

#[test]
fn a_phone_is_seen_when_it_authenticates_and_forgotten_when_revoked() {
    use crate::remote::devices::{CONNECTED_WITHIN, Seen};
    let (store, _dir) = store();
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let (token, device) = store.redeem(&code.digits, "Pixel", now, 1).unwrap();
    let before = store.presence();
    assert_eq!(
        (before.len(), before[0].seen),
        (1, None),
        "not seen until it asks"
    );
    let peer: std::net::IpAddr = "100.101.102.103".parse().unwrap();
    let later = now + Duration::from_secs(30);
    assert!(store.authenticate(&token, later, Some(peer)).is_some());
    let seen = store.presence()[0].seen;
    assert_eq!(
        seen,
        Some(Seen {
            at: later,
            peer: Some(peer)
        })
    );
    // A wrong token notes nothing.
    assert!(
        store
            .authenticate("bad", later + Duration::from_secs(5), None)
            .is_none()
    );
    assert_eq!(store.presence()[0].seen, seen);
    assert!(CONNECTED_WITHIN <= Duration::from_secs(60));
    store.revoke(&device.id);
    assert!(store.presence().is_empty());
    assert!(store.authenticate(&token, later, Some(peer)).is_none());
}

#[test]
fn the_new_code_screen_state_never_includes_a_token() {
    let (store, _dir) = store();
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let (token, _) = store.redeem(&code.digits, "p", now, 1).unwrap();
    let shown = format!("{:?}", store.presence());
    assert!(!shown.contains(&token));
}
