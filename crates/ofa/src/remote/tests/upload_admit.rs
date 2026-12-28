//! An upload is judged on its head, token and terminal key first, before its
//! megabytes are read: a stranger cannot make the server read them.

use super::api::{HOST, Stub, request};
use crate::remote::{
    api::Api,
    config::Settings,
    devices::Store,
    http::{
        FILE_PATH, Handler, IMAGE_PATH, MAX_BODY, Method, Reply, Response, bind, read_head, serve,
    },
};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{IpAddr, SocketAddr, TcpStream},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// A reader that hands out one request head, then fails if read again.
struct HeadOnly(Option<Vec<u8>>);

impl Read for HeadOnly {
    fn read(&mut self, buffer: &mut [u8]) -> std::io::Result<usize> {
        // A second read is the body being read: fail it, and so the test.
        let Some(head) = self.0.take() else {
            return Err(std::io::Error::other("the body was read"));
        };
        buffer[..head.len()].copy_from_slice(&head);
        Ok(head.len())
    }
}

/// A server running `handler`, stopped by setting the flag.
fn start(handler: Handler) -> (SocketAddr, Arc<AtomicBool>, JoinHandle<()>) {
    let listener = bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let address = listener.local_addr().unwrap();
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
    (address, stop, thread)
}

/// The API served as the app wires it, with a paired phone's token.
struct Server {
    address: SocketAddr,
    stop: Arc<AtomicBool>,
    thread: JoinHandle<()>,
    token: String,
    _dir: tempfile::TempDir,
}

impl Server {
    fn start(allow_terminal: bool) -> Self {
        let listener = bind("127.0.0.1:0".parse().unwrap()).unwrap();
        let address = listener.local_addr().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(Some(dir.path().to_owned())));
        let settings = Settings {
            allow_terminal,
            port: address.port(),
            ..Settings::default()
        };
        let api = Arc::new(Api::new(settings, store.clone(), Arc::new(Stub::default())));
        let now = Instant::now();
        let code = store.begin_pairing(now).unwrap();
        let body = json!({ "code": code.digits, "name": "Test phone" }).to_string();
        let host = format!("127.0.0.1:{}", address.port());
        let paired = api.handle(
            &request(Method::Post, "/api/pair", &host, None, Some(&body)),
            now,
            0,
        );
        let token = serde_json::from_slice::<Value>(&paired.body).unwrap()["token"]
            .as_str()
            .unwrap()
            .to_owned();
        let answering = api.clone();
        let handler = Handler::new(move |request| answering.reply(request, Instant::now(), 0))
            .admitting(move |request| api.admit(request, Instant::now()));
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
        Self {
            address,
            stop,
            thread,
            token,
            _dir: dir,
        }
    }

    fn stop(self) {
        self.stop.store(true, Ordering::Release);
        self.thread.join().unwrap();
    }
}

/// An upload's head declaring `length` bytes, sent alone; the body never is,
/// so a refusal is read without a reset from unread data.
fn head_only(address: SocketAddr, path: &str, token: Option<&str>, length: usize) -> String {
    let kind = if path == IMAGE_PATH {
        "image/png"
    } else {
        "application/octet-stream"
    };
    let mut head = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: {kind}\r\nX-OFA-Remote: 1\r\nContent-Length: {length}\r\n",
        address.port()
    );
    if let Some(token) = token {
        head.push_str(&format!("Authorization: Bearer {token}\r\n"));
    }
    head.push_str("\r\n");
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(head.as_bytes()).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    answer
}

#[test]
fn reading_a_head_leaves_a_large_body_unread() {
    let head = format!(
        "POST {FILE_PATH} HTTP/1.1\r\nHost: x\r\nContent-Length: {}\r\n\r\n",
        MAX_BODY * 100
    );
    let mut reader = HeadOnly(Some(head.into_bytes()));
    assert!(read_head(&mut reader, Instant::now() + Duration::from_secs(5)).is_ok());
}

#[test]
fn an_upload_without_a_valid_token_is_refused_before_its_body() {
    let server = Server::start(true);
    let large = 4 * 1024 * 1024;
    let missing = head_only(server.address, FILE_PATH, None, large);
    assert!(missing.starts_with("HTTP/1.1 401"), "{missing}");
    let wrong = head_only(server.address, IMAGE_PATH, Some("wrong"), large);
    assert!(wrong.starts_with("HTTP/1.1 401"), "{wrong}");
    assert!(wrong.contains("Connection: close"), "{wrong}");
    server.stop();
}

#[test]
fn an_upload_the_terminal_gate_refuses_is_refused_before_its_body() {
    let server = Server::start(false);
    let answer = head_only(
        server.address,
        IMAGE_PATH,
        Some(&server.token),
        4 * 1024 * 1024,
    );
    assert!(answer.starts_with("HTTP/1.1 403"), "{answer}");
    assert!(answer.contains("terminal_disabled"), "{answer}");
    server.stop();
}

#[test]
fn an_admitted_upload_is_read_and_answered() {
    let server = Server::start(true);
    let (address, token) = (server.address, &server.token);
    let mut picture = b"\x89PNG\r\n\x1a\n".to_vec();
    picture.resize(MAX_BODY + 1, 0);
    let mut message = format!(
        "POST {IMAGE_PATH} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: image/png\r\nX-OFA-Remote: 1\r\nAuthorization: Bearer {token}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
        address.port(),
        picture.len()
    )
    .into_bytes();
    message.extend_from_slice(&picture);
    let mut stream = TcpStream::connect(address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    stream.write_all(&message).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    server.stop();
}

#[test]
fn a_handler_that_judges_no_heads_refuses_every_large_body() {
    let (address, stop, thread) = start(Handler::new(|_| {
        Reply::Response(Response {
            body: b"read".to_vec(),
            headers: Vec::new(),
            status: 200,
        })
    }));
    let answer = head_only(address, IMAGE_PATH, Some("any"), MAX_BODY + 1);
    assert!(answer.starts_with("HTTP/1.1 413"), "{answer}");
    stop.store(true, Ordering::Release);
    thread.join().unwrap();
}

#[test]
fn refused_uploads_count_toward_the_lockout_once_each() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let settings = Settings {
        allow_terminal: true,
        ..Settings::default()
    };
    let api = Api::new(settings, store, Arc::new(Stub::default()));
    let now = Instant::now();
    let guesser = IpAddr::from([10, 0, 0, 1]);
    let upload = |peer| {
        let mut asked = request(Method::Post, FILE_PATH, HOST, Some("bad"), None);
        asked.headers.retain(|(name, _)| name != "content-type");
        asked
            .headers
            .push(("content-type".into(), "application/octet-stream".into()));
        asked.peer = Some(peer);
        api.admit(&asked, now).map_err(|refused| refused.status)
    };
    for _ in 0..9 {
        assert_eq!(upload(guesser), Err(401));
    }
    assert_eq!(upload(guesser), Err(401), "the tenth failure still answers");
    assert_eq!(upload(guesser), Err(429), "ten failures lock the address");
    assert_eq!(
        upload(IpAddr::from([10, 0, 0, 2])),
        Err(401),
        "another address is not locked"
    );
}

#[test]
fn a_refused_upload_sent_whole_still_reads_its_refusal() {
    let server = Server::start(true);
    let body = vec![0u8; 2 * 1024 * 1024];
    let mut message = format!(
        "POST {FILE_PATH} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nContent-Type: application/octet-stream\r\nX-OFA-Remote: 1\r\nAuthorization: Bearer wrong\r\nContent-Length: {}\r\n\r\n",
        server.address.port(),
        body.len()
    )
    .into_bytes();
    message.extend_from_slice(&body);
    let mut stream = TcpStream::connect(server.address).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    // The server drains what it refused, so the whole body goes out and the
    // refusal arrives, rather than a reset that would discard it.
    stream.write_all(&message).unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    assert!(answer.starts_with("HTTP/1.1 401"), "{answer}");
    server.stop();
}
