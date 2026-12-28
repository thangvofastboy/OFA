//! Turning remote control off, or forgetting a phone, ends what is already
//! open: a kept-alive connection answers nothing more and a live feed stops.

use super::api::{HOST, Stub, request};
use crate::remote::{
    api::Api,
    config::Settings,
    devices::Store,
    http::{Handler, Method, Reply, Response, bind, serve},
};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::TcpStream,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

fn echo() -> Handler {
    Handler::new(|request| {
        Reply::Response(Response {
            body: request.path.clone().into_bytes(),
            headers: Vec::new(),
            status: 200,
        })
    })
}

/// Reads one kept-alive answer ending in `tail`; the socket stays open.
fn read_answer(stream: &mut TcpStream, tail: &str) -> String {
    let mut bytes = Vec::new();
    let mut chunk = [0; 1024];
    while !String::from_utf8_lossy(&bytes).ends_with(tail) {
        let read = stream.read(&mut chunk).unwrap();
        assert!(read > 0, "closed early");
        bytes.extend_from_slice(&chunk[..read]);
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[test]
fn a_kept_alive_connection_answers_nothing_once_the_server_stops() {
    let listener = bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let address = listener.local_addr().unwrap();
    let handler = echo();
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
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(b"GET /one HTTP/1.1\r\nHost: x\r\n\r\n")
        .unwrap();
    assert!(read_answer(&mut stream, "/one").contains("keep-alive"));
    stop.store(true, Ordering::Release);
    thread.join().unwrap();
    stream
        .write_all(b"GET /two HTTP/1.1\r\nHost: x\r\n\r\n")
        .unwrap();
    let mut rest = String::new();
    let _ = stream.read_to_string(&mut rest);
    assert!(!rest.contains("/two"), "answered after stop: {rest}");
}

#[test]
fn a_live_feed_ends_once_the_server_stops() {
    let listener = bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let address = listener.local_addr().unwrap();
    let handler: Handler = Handler::new(|_| {
        Reply::Stream(Box::new(|out, present| {
            while present() {
                if out.write_all(b": tick\n\n").is_err() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }))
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
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream
        .write_all(b"GET /api/stream HTTP/1.1\r\nHost: x\r\n\r\n")
        .unwrap();
    read_answer(&mut stream, ": tick\n\n");
    stop.store(true, Ordering::Release);
    // Bounded: a feed that outlives the stop keeps writing and never ends.
    let deadline = Instant::now() + Duration::from_secs(2);
    stream
        .set_read_timeout(Some(Duration::from_millis(100)))
        .unwrap();
    let mut chunk = [0; 1024];
    let ended = loop {
        match stream.read(&mut chunk) {
            Ok(0) => break true,
            _ if Instant::now() >= deadline => break false,
            _ => {}
        }
    };
    assert!(ended, "the feed outlived the stop");
    thread.join().unwrap();
}

#[test]
fn a_forgotten_phones_live_feed_ends() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let api = Arc::new(Api::new(
        Settings::default(),
        store.clone(),
        Arc::new(Stub::default()),
    ));
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let body = json!({ "code": code.digits, "name": "Test phone" }).to_string();
    let paired = api.handle(
        &request(Method::Post, "/api/pair", HOST, None, Some(&body)),
        now,
        1_700_000_000,
    );
    let token = serde_json::from_slice::<Value>(&paired.body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let id = store.devices()[0].id.clone();
    let feed = request(Method::Get, "/api/stream", HOST, Some(&token), None);
    let Reply::Stream(run) = api.reply(&feed, now, 1_700_000_000) else {
        panic!("the feed did not open");
    };
    let mut out = Vec::new();
    let mut checks = 0;
    run(&mut out, &mut || {
        checks += 1;
        if checks == 1 {
            assert!(store.revoke(&id));
        }
        checks < 5
    });
    assert!(
        checks <= 2,
        "the feed kept running for a forgotten phone: {checks} checks"
    );
}

#[test]
fn failures_from_one_address_do_not_lock_out_another() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let api = Api::new(
        Settings::default(),
        store.clone(),
        Arc::new(Stub::default()),
    );
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let body = json!({ "code": code.digits, "name": "Test phone" }).to_string();
    let paired = api.handle(
        &request(Method::Post, "/api/pair", HOST, None, Some(&body)),
        now,
        0,
    );
    let token = serde_json::from_slice::<Value>(&paired.body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    let from = |token: &str, last: u8| {
        let mut asked = request(Method::Get, "/api/overview", HOST, Some(token), None);
        asked.peer = Some(std::net::IpAddr::from([192, 168, 1, last]));
        api.handle(&asked, now, 0).status
    };
    for _ in 0..10 {
        assert_eq!(from("bad", 66), 401);
    }
    assert_eq!(from(&token, 66), 429, "the guessing address waits");
    assert_eq!(
        from(&token, 7),
        200,
        "the phone elsewhere is not locked out"
    );
}

#[test]
fn a_locked_address_stays_locked_while_others_fail() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let api = Api::new(Settings::default(), store, Arc::new(Stub::default()));
    let now = Instant::now();
    let from = |peer: std::net::IpAddr| {
        let mut asked = request(Method::Get, "/api/overview", HOST, Some("bad"), None);
        asked.peer = Some(peer);
        api.handle(&asked, now, 0).status
    };
    let guesser = std::net::IpAddr::from([10, 0, 0, 1]);
    for _ in 0..10 {
        from(guesser);
    }
    assert_eq!(from(guesser), 429);
    // More failing addresses than are remembered do not free the locked one.
    for last in 0..100u8 {
        from(std::net::IpAddr::from([10, 0, 1, last]));
    }
    assert_eq!(from(guesser), 429, "the lock was forgotten");
    // Addresses of one IPv6 /64 count as one.
    for host in 0..10u16 {
        let peer = std::net::Ipv6Addr::new(0xfd00, 0, 0, 1, 0, 0, 0, host + 1);
        from(peer.into());
    }
    let same_net = std::net::Ipv6Addr::new(0xfd00, 0, 0, 1, 0, 0, 0, 99);
    assert_eq!(from(same_net.into()), 429);
}
