//! Refusals that must say what really happened: a failed cleanup ask is not
//! a served one, a tailnet device is not its neighbours, a busy app is not a
//! missing agent, an oversized upload reads its 413, and a phone that paired
//! again without unpairing does not take its old id's pages.
use super::api::{HOST, Stub, request};
use super::share::{LOOPBACK, PHONE, upper_server};
use crate::remote::{
    api::{Api, Backend, Failure},
    config::{PhoneCleanup, Settings},
    devices::Store,
    http::{FILE_PATH, Handler, MAX_IMAGE_BODY, Method, Reply, Response, bind, serve},
    last_reply::{self, Error},
    lockout::{Attempt, Lockout},
    pump::{Answer, AppBackend, Job},
    share::{ShareError, Shares},
};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{IpAddr, Ipv6Addr, TcpStream},
    path::PathBuf,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

#[test]
fn a_cleanup_ask_the_app_did_not_take_does_not_start_the_cooldown() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let stub = Arc::new(Stub::default());
    let settings = Settings {
        phone_cleanup: PhoneCleanup::Ask,
        ..Settings::default()
    };
    let api = Api::new(settings, store.clone(), stub.clone());
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let body = json!({ "code": code.digits, "name": "Phone" }).to_string();
    let paired = api.handle(
        &request(Method::Post, "/api/pair", HOST, None, Some(&body)),
        now,
        1_700_000_000,
    );
    let paired: Value = serde_json::from_slice(&paired.body).unwrap();
    let token = paired["token"].as_str().unwrap().to_owned();
    let ask = || {
        let asked = request(
            Method::Post,
            "/api/cleanup/ask",
            HOST,
            Some(&token),
            Some("{}"),
        );
        api.handle(&asked, now, 1_700_000_000).status
    };
    *stub.failure.lock().unwrap() = Some(Failure::Busy);
    assert_eq!(ask(), 503);
    *stub.failure.lock().unwrap() = Some(Failure::Refused("not local".into()));
    assert_eq!(ask(), 409, "a busy answer started the cooldown");
    assert_eq!(ask(), 200, "a refusal started the cooldown");
    assert_eq!(ask(), 429, "a served ask starts it");
}

fn v6(segments: [u16; 8]) -> Option<IpAddr> {
    Some(IpAddr::V6(Ipv6Addr::from(segments)))
}

#[test]
fn a_tailnet_device_is_locked_alone_and_a_lan_64_together() {
    let now = Instant::now();
    let mut lockout = Lockout::default();
    let tailnet = |last| v6([0xfd7a, 0x115c, 0xa1e0, 0, 0, 0, 0, last]);
    for _ in 0..10 {
        lockout.fail(now, tailnet(1), Attempt::Token);
    }
    assert!(lockout.locked(now, tailnet(1), Attempt::Token));
    assert!(
        !lockout.locked(now, tailnet(2), Attempt::Token),
        "one tailnet device locked out every phone"
    );
    let lan = |last| v6([0x2001, 0xdb8, 0, 1, 0, 0, 0, last]);
    for _ in 0..10 {
        lockout.fail(now, lan(1), Attempt::Token);
    }
    assert!(
        lockout.locked(now, lan(2), Attempt::Token),
        "a LAN /64 is one host"
    );
}

/// The pump's backend, its jobs answered by `answer` on a thread of its own.
fn backend(answer: impl FnOnce(Job) + Send + 'static) -> AppBackend {
    let (jobs, calls) = mpsc::sync_channel::<Job>(1);
    std::thread::spawn(move || {
        if let Ok(job) = calls.recv() {
            answer(job);
        }
    });
    AppBackend::new(jobs, async_channel::bounded(1).0)
}

#[test]
fn reading_aloud_says_busy_or_unanswered_rather_than_not_here() {
    let (jobs, calls) = mpsc::sync_channel::<Job>(1);
    drop(calls);
    let busy = AppBackend::new(jobs, async_channel::bounded(1).0);
    assert!(matches!(busy.last_reply("p1"), Err(Failure::Busy)));

    let unanswered = backend(drop);
    assert!(matches!(
        unanswered.last_reply("p1"),
        Err(Failure::Unavailable)
    ));

    let elsewhere = backend(|job| {
        let _ = job.reply.send(Ok(Answer::Attachable(None)));
    });
    assert!(matches!(
        elsewhere.last_reply("p1"),
        Err(Failure::Refused(message)) if message.contains("on this computer")
    ));
}

#[test]
fn an_unreadable_transcript_is_refused_without_its_path() {
    let path = PathBuf::from("/home/someone/.claude/projects/x/secret.jsonl");
    let read = Err(Error::Locate(crate::claude_session::Error::Read {
        path,
        source: std::io::Error::other("denied"),
    }));
    match last_reply::answer(read) {
        Err(Failure::Refused(message)) => assert!(!message.contains("secret"), "{message}"),
        other => panic!("not a refusal: {:?}", other.err()),
    }
    assert!(matches!(last_reply::answer(Err(Error::NoReply)), Ok(None)));
}

#[test]
fn an_upload_over_the_limit_sent_with_its_body_still_reads_its_413() {
    let listener = bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let address = listener.local_addr().unwrap();
    let stop = Arc::new(AtomicBool::new(false));
    let serving = stop.clone();
    let handler = Handler::new(|_| {
        Reply::Response(Response {
            body: b"read".to_vec(),
            headers: Vec::new(),
            status: 200,
        })
    });
    let thread = std::thread::spawn(move || {
        serve(
            &listener,
            crate::remote::http::Listener::Main,
            &Arc::default(),
            &handler,
            &serving,
        )
    });
    let mut message = format!(
        "POST {FILE_PATH} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\n\r\n",
        address.port(),
        MAX_IMAGE_BODY + 1
    )
    .into_bytes();
    message.extend_from_slice(&vec![0u8; MAX_IMAGE_BODY + 1]);
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    // Unread, these bytes would make the close a reset that loses the 413.
    stream.write_all(&message).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 413"), "{answer}");
    drop(stream);
    stop.store(true, Ordering::Release);
    thread.join().unwrap();
}

#[test]
fn a_phone_paired_again_without_unpairing_leaves_the_page_with_its_old_id() {
    let server = upper_server();
    let shares = Shares::new(|_| true);
    let public = shares.open(LOOPBACK, server, PHONE, LOOPBACK).unwrap();
    // The old id is still paired, so nothing is forgotten and the new id,
    // with only a device name in common, is refused.
    shares.forget_unpaired();
    assert!(matches!(
        shares.open(LOOPBACK, server, "phone-1-again", LOOPBACK),
        Err(ShareError::NotYours)
    ));
    assert_eq!(shares.list(PHONE), [(server, public)]);
}
