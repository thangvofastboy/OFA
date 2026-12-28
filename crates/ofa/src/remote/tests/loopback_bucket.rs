//! The phone and the peer listener count their connections apart, and on
//! loopback, where a peer PC arrives over an SSH forward, wrong tokens and
//! wrong pairing codes lock apart: a local process guessing tokens does not
//! lock pairing out, and pairing keeps its strict lockout. Elsewhere one
//! address keeps one count, as before.
use super::api::{HOST, Stub, request};
use crate::remote::{
    api::Api,
    config::Settings,
    devices::Store,
    http::{Handler, Listener, MAX_PER_PEER, Method, Peers, Reply, Response, bind, serve},
    lockout::{Attempt, Lockout},
};
use serde_json::json;
use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::LOCALHOST);

fn lan() -> Option<IpAddr> {
    Some(IpAddr::from([192, 168, 1, 5]))
}

#[test]
fn loopback_token_failures_do_not_lock_loopback_pairing() {
    let now = Instant::now();
    let mut lockout = Lockout::default();
    for _ in 0..10 {
        lockout.fail(now, Some(LOOPBACK), Attempt::Token);
    }
    assert!(lockout.locked(now, Some(LOOPBACK), Attempt::Token));
    assert!(!lockout.locked(now, Some(LOOPBACK), Attempt::Pair));
    let v6 = Some(IpAddr::V6(Ipv6Addr::LOCALHOST));
    for _ in 0..10 {
        lockout.fail(now, v6, Attempt::Token);
    }
    assert!(!lockout.locked(now, v6, Attempt::Pair));
}

#[test]
fn loopback_pairing_keeps_its_strict_lockout_apart_from_tokens() {
    let now = Instant::now();
    let mut lockout = Lockout::default();
    for _ in 0..9 {
        lockout.fail(now, Some(LOOPBACK), Attempt::Pair);
    }
    assert!(!lockout.locked(now, Some(LOOPBACK), Attempt::Pair));
    lockout.fail(now, Some(LOOPBACK), Attempt::Pair);
    assert!(lockout.locked(now, Some(LOOPBACK), Attempt::Pair));
    assert!(!lockout.locked(now, Some(LOOPBACK), Attempt::Token));
}

#[test]
fn elsewhere_tokens_and_codes_share_one_count_as_before() {
    let now = Instant::now();
    let mut lockout = Lockout::default();
    for _ in 0..5 {
        lockout.fail(now, lan(), Attempt::Token);
        lockout.fail(now, lan(), Attempt::Pair);
    }
    assert!(lockout.locked(now, lan(), Attempt::Token));
    assert!(lockout.locked(now, lan(), Attempt::Pair));
}

#[test]
fn a_local_token_guesser_leaves_loopback_pairing_open_through_the_api() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let api = Api::new(
        Settings::default(),
        store.clone(),
        Arc::new(Stub::default()),
    );
    let now = Instant::now();
    let local = |mut request: crate::remote::http::Request| {
        request.peer = Some(LOOPBACK);
        request
    };
    for _ in 0..10 {
        let answer = api.handle(
            &local(request(
                Method::Get,
                "/api/overview",
                HOST,
                Some("wrong"),
                None,
            )),
            now,
            1,
        );
        assert_eq!(answer.status, 401);
    }
    let locked = api.handle(
        &local(request(
            Method::Get,
            "/api/overview",
            HOST,
            Some("wrong"),
            None,
        )),
        now,
        1,
    );
    assert_eq!(locked.status, 429);
    let code = store.begin_pairing(now).unwrap();
    let body = json!({ "code": code.digits, "name": "Peer" }).to_string();
    let paired = api.handle(
        &local(request(Method::Post, "/api/pair", HOST, None, Some(&body))),
        now,
        1,
    );
    assert_eq!(
        paired.status,
        200,
        "{:?}",
        String::from_utf8_lossy(&paired.body)
    );
}

fn serve_on(peers: Arc<Peers>) -> (SocketAddr, Arc<AtomicBool>, std::thread::JoinHandle<()>) {
    let listener = bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let address = listener.local_addr().unwrap();
    let handler = Handler::new(|_| {
        Reply::Response(Response {
            body: b"ok".to_vec(),
            headers: Vec::new(),
            status: 200,
        })
    });
    let stop = Arc::new(AtomicBool::new(false));
    let serving = stop.clone();
    let thread =
        std::thread::spawn(move || serve(&listener, Listener::Main, &peers, &handler, &serving));
    (address, stop, thread)
}

fn ask(address: SocketAddr) -> (TcpStream, String) {
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(b"GET /x HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n")
        .unwrap();
    let mut bytes = Vec::new();
    let mut chunk = [0; 512];
    while !bytes.ends_with(b"ok") {
        match stream.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(read) => bytes.extend_from_slice(&chunk[..read]),
        }
    }
    (stream, String::from_utf8_lossy(&bytes).into_owned())
}

#[test]
fn a_full_phone_listener_leaves_the_peer_listener_its_own_places() {
    let (main, stop_main, main_thread) = serve_on(Arc::new(Peers::default()));
    let (peer, stop_peer, peer_thread) = serve_on(Arc::new(Peers::default()));
    let held: Vec<_> = (0..MAX_PER_PEER).map(|_| ask(main)).collect();
    assert!(
        held.iter()
            .all(|(_, answer)| answer.starts_with("HTTP/1.1 200"))
    );
    let (_, answer) = ask(peer);
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    drop(held);
    stop_main.store(true, Ordering::Release);
    stop_peer.store(true, Ordering::Release);
    main_thread.join().unwrap();
    peer_thread.join().unwrap();
}
