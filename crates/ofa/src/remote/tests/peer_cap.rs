//! One address holds only a few connections at once, so one LAN host cannot
//! take every connection; a freed place is served again.

use crate::remote::http::{Handler, MAX_PER_PEER, Reply, Response, bind, peer_key, serve};
use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv6Addr, SocketAddr, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

/// Asks for `/ok` on `stream`, keeping it open, and returns the answer's head
/// and body; an answer that closes the connection ends early.
fn ask(stream: &mut TcpStream) -> String {
    let _ = stream.write_all(b"GET /ok HTTP/1.1\r\nHost: x\r\n\r\n");
    let mut bytes = Vec::new();
    let mut chunk = [0; 1024];
    while !String::from_utf8_lossy(&bytes).ends_with("/ok") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => bytes.extend_from_slice(&chunk[..read]),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn connect(address: SocketAddr) -> TcpStream {
    let stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
}

#[test]
fn one_address_holds_only_a_few_connections_and_a_freed_one_is_served() {
    let listener = bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let address = listener.local_addr().unwrap();
    let handler = Handler::new(|request| {
        Reply::Response(Response {
            body: request.path.clone().into_bytes(),
            headers: Vec::new(),
            status: 200,
        })
    });
    let stop = Arc::new(AtomicBool::new(false));
    let serving = stop.clone();
    let thread = std::thread::spawn(move || {
        serve(
            &listener,
            crate::remote::http::Listener::Main,
            &Arc::default(),
            &handler,
            &serving,
        )
    });

    // Each is answered and kept open, so each holds its place.
    let mut held: Vec<TcpStream> = (0..MAX_PER_PEER).map(|_| connect(address)).collect();
    for stream in &mut held {
        let answer = ask(stream);
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    }
    let mut extra = connect(address);
    let mut refused = String::new();
    let _ = extra.read_to_string(&mut refused);
    assert!(refused.starts_with("HTTP/1.1 503"), "{refused}");

    drop(held.pop());
    // The server sees the close on its next read; bounded, not a fixed sleep.
    let deadline = Instant::now() + Duration::from_secs(5);
    let served = loop {
        let answer = ask(&mut connect(address));
        if answer.starts_with("HTTP/1.1 200") {
            break true;
        }
        if Instant::now() >= deadline {
            break false;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(served, "the freed place was not served again");
    stop.store(true, Ordering::Release);
    thread.join().unwrap();
}

#[test]
fn an_ipv6_peer_counts_by_its_64_unless_it_is_loopback_or_tailscale() {
    let lan = |host| IpAddr::from(Ipv6Addr::new(0xfd00, 0, 0, 1, 0, 0, 0, host));
    assert_eq!(peer_key(lan(1)), peer_key(lan(2)), "one /64 is one host");
    let tailnet = |host| IpAddr::from(Ipv6Addr::new(0xfd7a, 0x115c, 0xa1e0, 0, 0, 0, 0, host));
    assert_ne!(
        peer_key(tailnet(1)),
        peer_key(tailnet(2)),
        "each is a device"
    );
    assert_eq!(peer_key(tailnet(1)), tailnet(1));
    let loopback = IpAddr::from(Ipv6Addr::LOCALHOST);
    assert_eq!(peer_key(loopback), loopback);
    let v4 = IpAddr::from([100, 64, 0, 9]);
    assert_eq!(peer_key(v4), v4);
}
