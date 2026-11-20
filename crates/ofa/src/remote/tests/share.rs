use crate::remote::share::{MAX_SHARES, ShareError, Shares};
use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, Shutdown, TcpListener, TcpStream},
    time::Duration,
};

pub(super) const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);
/// The paired phone that shares, by its device id.
pub(super) const PHONE: &str = "phone-1";

/// A tiny server on this machine's loopback that answers each connection with
/// what it was sent, upper-cased, so a relayed exchange can be checked.
pub(super) fn upper_server() -> u16 {
    let listener = TcpListener::bind((LOOPBACK, 0)).unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut stream = stream;
                let mut buffer = [0u8; 64];
                let read = stream.read(&mut buffer).unwrap_or(0);
                let _ = stream.write_all(&buffer[..read].to_ascii_uppercase());
            });
        }
    });
    port
}

pub(super) fn exchange(port: u16, text: &[u8]) -> Vec<u8> {
    let mut stream = TcpStream::connect((LOOPBACK, port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    // A relay that turns the connection away may close it before the write
    // or the shutdown: either then fails, and the answer, empty, says so.
    let _ = stream.write_all(text);
    let _ = stream.shutdown(Shutdown::Write);
    let mut answer = Vec::new();
    let _ = stream.read_to_end(&mut answer);
    answer
}

#[test]
fn a_shared_page_relays_both_ways_for_the_phone_that_asked() {
    let server = upper_server();
    let shares = Shares::new(|_| true);
    let public = shares.open(LOOPBACK, server, PHONE, LOOPBACK).unwrap();
    assert_eq!(exchange(public, b"hello"), b"HELLO");
    // Sharing again keeps the same relay.
    assert_eq!(
        shares.open(LOOPBACK, server, PHONE, LOOPBACK).unwrap(),
        public
    );
    assert_eq!(shares.list(PHONE), [(server, public)]);
    assert!(shares.close(server, PHONE).unwrap());
    assert!(shares.list(PHONE).is_empty());
}

#[test]
fn another_address_is_turned_away_unread() {
    let server = upper_server();
    let shares = Shares::new(|_| true);
    // The phone is somewhere else, so a connection from this machine is not it.
    let elsewhere = IpAddr::V4(Ipv4Addr::new(100, 64, 0, 9));
    let public = shares.open(LOOPBACK, server, PHONE, elsewhere).unwrap();
    assert_eq!(exchange(public, b"hello"), b"");
}

#[test]
fn a_port_nothing_listens_on_is_refused_and_shares_are_bounded() {
    let shares = Shares::new(|_| true);
    let closed = TcpListener::bind((LOOPBACK, 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    assert!(
        matches!(shares.open(LOOPBACK, closed, PHONE, LOOPBACK), Err(ShareError::Closed(port)) if port == closed)
    );
    let servers: Vec<u16> = (0..=MAX_SHARES).map(|_| upper_server()).collect();
    for server in &servers[..MAX_SHARES] {
        shares.open(LOOPBACK, *server, PHONE, LOOPBACK).unwrap();
    }
    assert!(matches!(
        shares.open(LOOPBACK, servers[MAX_SHARES], PHONE, LOOPBACK),
        Err(ShareError::Full)
    ));
}

#[test]
fn only_the_phone_that_opened_a_page_closes_it() {
    let server = upper_server();
    let shares = Shares::new(|_| true);
    shares.open(LOOPBACK, server, PHONE, LOOPBACK).unwrap();
    assert!(matches!(
        shares.close(server, "phone-2"),
        Err(ShareError::NotYours)
    ));
    assert!(shares.close(server, PHONE).unwrap());
}

#[test]
fn closing_a_page_cuts_the_connections_it_carries() {
    // A server that keeps its connection open and says nothing, as a websocket would.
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
    assert!(shares.close(server, PHONE).unwrap());
    let mut byte = [0u8; 1];
    let started = std::time::Instant::now();
    let ended = stream.read(&mut byte);
    // Ended, not timed out: the relay cut the connection when the page closed.
    assert!(
        started.elapsed() < Duration::from_secs(4),
        "the connection stayed open"
    );
    let cut = match ended {
        Ok(n) => n == 0,
        Err(error) => !matches!(
            error.kind(),
            std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
        ),
    };
    assert!(cut, "the relay kept the connection after the page closed");
}
