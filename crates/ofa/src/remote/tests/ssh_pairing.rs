//! A code issued over SSH has its own slot beside the screen's. Only the
//! peer listener compares it: sent to the phone listener it is an ordinary
//! wrong code. Each wrong guess costs a try on every live code, and the
//! device it pairs is a peer that starts unapproved.
use super::api::{HOST, Stub, request};
use crate::remote::{
    api::Api,
    config::Settings,
    devices::{Kind, Origin, Store},
    http::{Listener, Method},
};
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::Arc,
    time::Instant,
};

const ISSUED: i64 = 1_700_000_000;

fn reported() -> Option<IpAddr> {
    Some(IpAddr::V4(Ipv4Addr::new(192, 0, 2, 7)))
}

#[test]
fn an_ssh_code_pairs_an_unapproved_peer_and_leaves_the_screen_code_working() {
    let store = Store::open(None);
    let now = Instant::now();
    let screen = store.begin_pairing(now).unwrap();
    let ssh = store.begin_ssh_pairing(now, ISSUED, reported()).unwrap();
    let (_, peer) = store
        .redeem_on(&ssh.digits, "Peer", now, ISSUED + 30, Listener::Peer)
        .unwrap();
    assert_eq!(
        (peer.kind, peer.origin, peer.approved),
        (Kind::Peer, Origin::Ssh, false)
    );
    assert_eq!(
        store.code(now),
        Some(screen.clone()),
        "the screen code survives"
    );
    let (_, phone) = store
        .redeem_on(&screen.digits, "Phone", now, 1, Listener::Main)
        .unwrap();
    assert_eq!((phone.kind, phone.approved), (Kind::Phone, true));
}

#[test]
fn an_ssh_pairing_keeps_when_its_code_was_issued_and_the_reported_client() {
    let store = Store::open(None);
    let now = Instant::now();
    let ssh = store.begin_ssh_pairing(now, ISSUED, reported()).unwrap();
    let (_, peer) = store
        .redeem_on(&ssh.digits, "Peer", now, ISSUED + 30, Listener::Peer)
        .unwrap();
    assert_eq!(
        (peer.created, peer.code_issued, peer.reported_from),
        (ISSUED + 30, Some(ISSUED), reported())
    );
    // A screen pairing has neither.
    let screen = store.begin_pairing(now).unwrap();
    let (_, phone) = store
        .redeem_on(&screen.digits, "Phone", now, 1, Listener::Main)
        .unwrap();
    assert_eq!((phone.code_issued, phone.reported_from), (None, None));
}

#[test]
fn an_ssh_code_sent_to_the_phone_listener_is_a_wrong_code_that_costs_both_a_try() {
    let store = Store::open(None);
    let now = Instant::now();
    let screen = store.begin_pairing(now).unwrap();
    let ssh = store.begin_ssh_pairing(now, ISSUED, None).unwrap();
    for _ in 0..4 {
        assert!(
            store
                .redeem_on(&ssh.digits, "x", now, 1, Listener::Main)
                .is_err()
        );
    }
    // Four tries spent on each: the SSH code still pairs on the peer listener.
    let (_, peer) = store
        .redeem_on(&ssh.digits, "x", now, 1, Listener::Peer)
        .unwrap();
    assert_eq!(peer.origin, Origin::Ssh);
    // The screen code took the same four: one more wrong guess ends it.
    assert!(
        store
            .redeem_on("not-it", "x", now, 1, Listener::Main)
            .is_err()
    );
    assert!(
        store
            .redeem_on(&screen.digits, "x", now, 1, Listener::Main)
            .is_err()
    );
}

#[test]
fn with_only_an_ssh_code_live_the_phone_listener_never_redeems_it() {
    let store = Store::open(None);
    let now = Instant::now();
    let ssh = store.begin_ssh_pairing(now, ISSUED, None).unwrap();
    for _ in 0..5 {
        assert!(
            store
                .redeem_on(&ssh.digits, "x", now, 1, Listener::Main)
                .is_err()
        );
    }
    assert!(
        store
            .redeem_on(&ssh.digits, "x", now, 1, Listener::Peer)
            .is_err()
    );
    assert!(store.devices().is_empty());
}

#[test]
fn the_phone_listener_answers_an_ssh_code_with_the_generic_bad_code() {
    let store = Arc::new(Store::open(None));
    let api = Api::new(
        Settings::default(),
        store.clone(),
        Arc::new(Stub::default()),
    );
    let now = Instant::now();
    let ssh = store.begin_ssh_pairing(now, ISSUED, None).unwrap();
    let body = json!({ "code": ssh.digits, "name": "x" }).to_string();
    let mut sent = request(Method::Post, "/api/pair", HOST, None, Some(&body));
    sent.listener = Listener::Main;
    let answer = api.handle(&sent, now, ISSUED);
    let parsed: Value = serde_json::from_slice(&answer.body).unwrap();
    assert_eq!((answer.status, &parsed["error"]), (401, &json!("bad_code")));
    assert!(store.devices().is_empty());
}

#[test]
fn a_wrong_guess_costs_a_try_on_every_live_code() {
    let store = Store::open(None);
    let now = Instant::now();
    let screen = store.begin_pairing(now).unwrap();
    let ssh = store.begin_ssh_pairing(now, ISSUED, None).unwrap();
    let wrong = (0..)
        .map(|n: u32| format!("{n:06}"))
        .find(|guess| *guess != screen.digits && *guess != ssh.digits)
        .unwrap();
    for _ in 0..5 {
        assert!(
            store
                .redeem_on(&wrong, "x", now, 1, Listener::Peer)
                .is_err()
        );
    }
    // Five tries in all, not five per code: both are spent.
    assert!(
        store
            .redeem_on(&ssh.digits, "x", now, 1, Listener::Peer)
            .is_err()
    );
    assert!(
        store
            .redeem_on(&screen.digits, "x", now, 1, Listener::Main)
            .is_err()
    );
}
