//! A shared page belongs to the paired phone that opened it: another phone
//! cannot reuse, close or see it, and the owner keeps it when its address moves.

use super::share::{LOOPBACK, PHONE, exchange, upper_server};
use crate::remote::share::{ShareError, Shares};
use std::{
    io::Read,
    net::{IpAddr, Ipv4Addr, TcpListener, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const OTHER: &str = "phone-2";

#[test]
fn another_phone_cannot_reuse_close_or_see_a_shared_page() {
    let server = upper_server();
    let shares = Shares::new(|_| true);
    let public = shares.open(LOOPBACK, server, PHONE, LOOPBACK).unwrap();
    assert!(matches!(
        shares.open(LOOPBACK, server, OTHER, LOOPBACK),
        Err(ShareError::NotYours)
    ));
    assert!(matches!(
        shares.close(server, OTHER),
        Err(ShareError::NotYours)
    ));
    assert!(shares.list(OTHER).is_empty());
    assert_eq!(shares.list(PHONE), [(server, public)]);
    // Refusing the other phone left the owner's relay working.
    assert_eq!(exchange(public, b"still"), b"STILL");
}

#[test]
fn sharing_again_from_a_new_address_moves_the_relay_there() {
    let server = upper_server();
    let shares = Shares::new(|_| true);
    let before = IpAddr::V4(Ipv4Addr::new(100, 64, 0, 9));
    let public = shares.open(LOOPBACK, server, PHONE, before).unwrap();
    assert_eq!(exchange(public, b"hello"), b"", "not yet this address");
    assert_eq!(
        shares.open(LOOPBACK, server, PHONE, LOOPBACK).unwrap(),
        public
    );
    assert_eq!(exchange(public, b"hello"), b"HELLO");
}

#[test]
fn moving_the_relay_cuts_connections_from_the_old_address() {
    // A server that keeps its connection open and says nothing.
    let listener = TcpListener::bind((LOOPBACK, 0)).unwrap();
    let server = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let held: Vec<_> = listener.incoming().flatten().collect();
        std::thread::sleep(Duration::from_secs(30));
        drop(held);
    });
    let shares = Shares::new(|_| true);
    let public = shares.open(LOOPBACK, server, PHONE, LOOPBACK).unwrap();
    let mut stream = TcpStream::connect((LOOPBACK, public)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let moved = IpAddr::V4(Ipv4Addr::new(100, 64, 0, 9));
    assert_eq!(shares.open(LOOPBACK, server, PHONE, moved).unwrap(), public);
    let started = Instant::now();
    let mut byte = [0u8; 1];
    let ended = stream.read(&mut byte);
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "the old address's connection stayed open"
    );
    let cut = match ended {
        Ok(n) => n == 0,
        Err(error) => !matches!(
            error.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ),
    };
    assert!(cut, "the relay kept the old address's connection");
}

/// Shares whose phone `PHONE` stays paired while the flag is set.
fn revocable() -> (Shares, Arc<AtomicBool>) {
    let paired = Arc::new(AtomicBool::new(true));
    let flag = paired.clone();
    let shares = Shares::new(move |id| id != PHONE || flag.load(Ordering::Acquire));
    (shares, paired)
}

#[test]
fn a_phone_no_longer_paired_loses_its_pages() {
    let server = upper_server();
    let (shares, paired) = revocable();
    let public = shares.open(LOOPBACK, server, PHONE, LOOPBACK).unwrap();
    shares.forget_unpaired();
    assert_eq!(
        shares.list(PHONE),
        [(server, public)],
        "a paired phone keeps it"
    );
    paired.store(false, Ordering::Release);
    shares.forget_unpaired();
    assert!(shares.list(PHONE).is_empty());
    // Paired again under a new id, the phone shares the same page.
    assert!(shares.open(LOOPBACK, server, OTHER, LOOPBACK).is_ok());
}

#[test]
fn a_relay_ends_on_its_own_once_its_phone_is_revoked() {
    // A server that keeps its connection open and says nothing.
    let listener = TcpListener::bind((LOOPBACK, 0)).unwrap();
    let server = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        let held: Vec<_> = listener.incoming().flatten().collect();
        std::thread::sleep(Duration::from_secs(30));
        drop(held);
    });
    let (shares, paired) = revocable();
    let public = shares.open(LOOPBACK, server, PHONE, LOOPBACK).unwrap();
    let mut stream = TcpStream::connect((LOOPBACK, public)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(8)))
        .unwrap();
    std::thread::sleep(Duration::from_millis(200));
    // Revoked on the desktop: nothing here is told, the relay notices.
    paired.store(false, Ordering::Release);
    let started = Instant::now();
    let mut byte = [0u8; 1];
    let ended = stream.read(&mut byte);
    assert!(
        started.elapsed() < Duration::from_secs(6),
        "the revoked phone's connection stayed open"
    );
    let cut = match ended {
        Ok(n) => n == 0,
        Err(error) => !matches!(
            error.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ),
    };
    assert!(cut, "the relay kept the revoked phone's connection");
    assert!(
        shares.list(PHONE).is_empty(),
        "the ended relay is still listed"
    );
}
