//! The client proves the far end of the forward holds the key read over SSH
//! before it sends a code, token or secret, on every request. A process that
//! took the peer port gets nothing: one that does not answer, one holding
//! another key, or one answering the hello badly. A relay to the phone
//! listener, which never signs, is in `remote/tests/peer_hello.rs`.
use super::*;
use crate::remote::{
    PeerListener,
    peer::{
        link::{self, Client, Credential, Ready, Unready},
        secret::Secret,
    },
    peer_identity,
};
use ed25519_dalek::SigningKey;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

const SECRET: &str = "terminal-secret-0123456789";
const CODE: &str = "123456";

/// One request a fake server read.
#[derive(Clone, Debug)]
struct Seen {
    path: String,
    headers: Vec<(String, String)>,
    body: String,
}

impl Seen {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map(|(_, value)| value.as_str())
    }
}

/// What a fake does with a request: answer it, or hold it unanswered.
enum Answer {
    Json(u16, Value),
    Silent,
}

/// A process on the forward's far end, recording all it was sent.
struct Fake {
    port: NonZeroU16,
    seen: Arc<Mutex<Vec<Seen>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Fake {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(("127.0.0.1", self.port.get()));
        if let Some(thread) = self.thread.take() {
            thread.join().unwrap();
        }
    }
}

impl Fake {
    fn start(answer: impl Fn(&Seen) -> Answer + Send + 'static) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::thread::spawn({
            let (seen, stop) = (seen.clone(), stop.clone());
            move || {
                let mut held = Vec::new();
                for stream in listener.incoming() {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    let Ok(mut stream) = stream else { continue };
                    let Some(request) = read_request(&mut stream) else {
                        continue;
                    };
                    seen.lock().unwrap().push(request.clone());
                    match answer(&request) {
                        Answer::Json(status, body) => {
                            let body = body.to_string();
                            let _ = write!(
                                stream,
                                "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                                body.len()
                            );
                        }
                        Answer::Silent => held.push(stream),
                    }
                }
            }
        });
        Self {
            port,
            seen,
            stop,
            thread: Some(thread),
        }
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }

    fn client(&self, key: &SigningKey) -> Client {
        Client::new(
            self.port,
            *key.verifying_key().as_bytes(),
            Duration::from_secs(2),
        )
    }
}

fn read_request(stream: &mut TcpStream) -> Option<Seen> {
    stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let path = line.split_whitespace().nth(1)?.to_owned();
    let mut headers = Vec::new();
    loop {
        let mut line = String::new();
        reader.read_line(&mut line).ok()?;
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        let (key, value) = line.split_once(':')?;
        headers.push((key.trim().to_owned(), value.trim().to_owned()));
    }
    let length = headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, value)| value.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0; length];
    reader.read_exact(&mut body).ok()?;
    Some(Seen {
        path,
        headers,
        body: String::from_utf8_lossy(&body).into_owned(),
    })
}

fn key(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}

/// Signs the hello with `key`, then answers every other path with a
/// pairing and `status`.
fn holder(key: SigningKey, status: u16) -> impl Fn(&Seen) -> Answer {
    move |seen| {
        if seen.path == "/api/peer/hello" {
            let body: Value = serde_json::from_str(&seen.body).unwrap();
            let nonce = peer_identity::from_hex::<32>(body["nonce"].as_str().unwrap()).unwrap();
            let signature = peer_identity::sign(&key, &nonce);
            return Answer::Json(200, json!({ "signature": peer_identity::hex(&signature) }));
        }
        Answer::Json(
            status,
            json!({ "token": TOKEN, "device": { "id": "dev-1" }, "error": "x" }),
        )
    }
}

/// Nothing secret reached the fake: no code, no token, no secret.
fn assert_got_nothing(seen: &[Seen]) {
    for request in seen {
        assert_eq!(request.path, "/api/peer/hello", "{request:?}");
        assert!(request.header("authorization").is_none(), "{request:?}");
        assert!(
            request.header("x-ofa-terminal-secret").is_none(),
            "{request:?}"
        );
        assert!(!request.body.contains(CODE), "{request:?}");
        assert!(!request.body.contains("code"), "{request:?}");
    }
}

fn token_request(client: &Client) -> Result<Value> {
    let token = Token::new(TOKEN.to_owned());
    let secret = Secret::parse(SECRET).unwrap();
    client.send(
        "/api/command",
        Some(json!({})),
        Credential::Token {
            token: &token,
            secret: Some(&secret),
        },
    )
}

#[test]
fn a_holder_of_the_pinned_key_gets_the_code_and_then_the_token() {
    let fake = Fake::start(holder(key(1), 200));
    let client = fake.client(&key(1));
    let paired = client.pair(CODE, "Desk").unwrap();
    assert_eq!(
        (paired.device_id.as_str(), paired.token.expose()),
        ("dev-1", TOKEN)
    );
    token_request(&client).unwrap();
    let seen = fake.seen();
    let paths: Vec<&str> = seen.iter().map(|seen| seen.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            "/api/peer/hello",
            "/api/pair",
            "/api/peer/hello",
            "/api/command"
        ],
        "every request proves first"
    );
    assert!(seen[1].body.contains(CODE));
    assert_eq!(
        seen[3].header("authorization"),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    assert_eq!(seen[3].header("x-ofa-terminal-secret"), Some(SECRET));
}

#[test]
fn a_squatter_with_another_key_gets_no_code_token_or_secret() {
    let fake = Fake::start(holder(key(2), 200));
    let client = fake.client(&key(1));
    assert!(matches!(client.pair(CODE, "Desk"), Err(Error::BadProof)));
    assert!(matches!(token_request(&client), Err(Error::BadProof)));
    assert_got_nothing(&fake.seen());
}

#[test]
fn a_squatter_that_never_answers_gets_nothing() {
    let fake = Fake::start(|_| Answer::Silent);
    let client = fake.client(&key(1));
    assert!(matches!(
        client.pair(CODE, "Desk"),
        Err(Error::Unreachable(_))
    ));
    assert_got_nothing(&fake.seen());
}

#[test]
fn a_squatter_that_answers_the_hello_badly_gets_nothing() {
    for answer in [
        json!({}),
        json!({ "signature": "zz" }),
        json!({ "signature": "00".repeat(64) }),
    ] {
        let fake = Fake::start(move |_| Answer::Json(200, answer.clone()));
        let client = fake.client(&key(1));
        assert!(matches!(token_request(&client), Err(Error::BadProof)));
        assert_got_nothing(&fake.seen());
    }
}

#[test]
fn refusals_come_back_typed() {
    for (status, expected) in [(401, "Unauthorized"), (429, "Locked"), (500, "Refused")] {
        let fake = Fake::start(holder(key(1), status));
        let error = fake.client(&key(1)).pair(CODE, "Desk").unwrap_err();
        let matched = match expected {
            "Unauthorized" => matches!(error, Error::Unauthorized),
            "Locked" => matches!(error, Error::Locked),
            _ => matches!(error, Error::Refused { status: 500 }),
        };
        assert!(matched, "{status}: {error:?}");
    }
}

#[test]
fn a_forward_that_is_gone_is_unreachable() {
    let port = {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap()
    };
    let client = Client::new(
        port,
        *key(1).verifying_key().as_bytes(),
        Duration::from_secs(2),
    );
    assert!(matches!(
        client.pair(CODE, "Desk"),
        Err(Error::Unreachable(_))
    ));
}

fn status(listener: Value, key: Option<String>) -> Vec<u8> {
    json!({
        "peer_link": true,
        "peer_port": 7879,
        "peer_listener": listener,
        "peer_key": key,
        "devices": 0,
        "something_new": true,
    })
    .to_string()
    .into_bytes()
}

#[test]
fn only_a_serving_peer_listener_with_a_key_is_ready() {
    let public = peer_identity::hex(key(1).verifying_key().as_bytes());
    let serving = json!({ "state": "serving", "address": "127.0.0.1:7879" });
    assert_eq!(
        link::ready(&status(serving.clone(), Some(public.clone()))).unwrap(),
        Ready {
            peer_port: NonZeroU16::new(7879).unwrap(),
            server_key: *key(1).verifying_key().as_bytes(),
        }
    );
    let cases = [
        (
            json!({ "state": "off" }),
            Some(public.clone()),
            Unready::LinkOff,
        ),
        (
            json!({ "state": "unconfirmed" }),
            Some(public.clone()),
            Unready::Unconfirmed,
        ),
        (
            json!({ "state": "failed", "address": "127.0.0.1:7879", "reason": "in_use" }),
            Some(public.clone()),
            Unready::PortFailed,
        ),
        (
            json!({ "state": "serving", "address": "127.0.0.1:7878" }),
            Some(public.clone()),
            Unready::PortMismatch,
        ),
        (serving.clone(), None, Unready::NoKey),
        (serving.clone(), Some("ab".into()), Unready::NoKey),
        (Value::Null, Some(public.clone()), Unready::NotRunning),
    ];
    for (listener, key, expected) in cases {
        let error = link::ready(&status(listener.clone(), key)).unwrap_err();
        assert!(
            matches!(error, Error::NotReady(reason) if reason == expected),
            "{listener}: {error:?}"
        );
    }
    let off = json!({ "peer_link": false, "peer_port": 7879, "peer_listener": serving, "peer_key": public });
    assert!(matches!(
        link::ready(off.to_string().as_bytes()),
        Err(Error::NotReady(Unready::LinkOff))
    ));
    let zero =
        json!({ "peer_link": true, "peer_port": 0, "peer_listener": serving, "peer_key": public });
    assert!(matches!(
        link::ready(zero.to_string().as_bytes()),
        Err(Error::NotReady(Unready::LinkOff))
    ));
    assert!(matches!(link::ready(b"not json"), Err(Error::BadStatus(_))));
    let _ = PeerListener::Off;
}

#[test]
fn an_issued_code_is_six_digits_and_nothing_else() {
    assert_eq!(
        link::issued_code(br#"{"code":"012345","expires_in":120}"#).unwrap(),
        "012345"
    );
    for bad in [
        &br#"{"code":"12345"}"#[..],
        br#"{"code":"12345a"}"#,
        br#"{"code":"1234567"}"#,
        br#"{}"#,
    ] {
        assert!(link::issued_code(bad).is_err());
    }
}

#[test]
fn the_ssh_scripts_pass_the_browser_shim_over() {
    let script = link::status_script();
    assert!(script.starts_with("set -- remote status --json\n"));
    assert!(script.contains(r##"[ "$(head -c 2 "$dir/ofa")" = "#!" ] && continue"##));
    assert!(link::pair_code_script().starts_with("set -- remote pair-code --json\n"));
}

#[test]
fn a_connect_refuses_a_key_or_port_other_than_the_pinned_ones() {
    let mut pinned = peer("desk");
    pinned.server_key = peer_identity::hex(key(1).verifying_key().as_bytes());
    let ready = Ready {
        peer_port: pinned.peer_port,
        server_key: *key(1).verifying_key().as_bytes(),
    };
    assert_eq!(link::pinned(&pinned, ready).unwrap(), ready);
    let other_key = Ready {
        server_key: *key(2).verifying_key().as_bytes(),
        ..ready
    };
    assert!(matches!(
        link::pinned(&pinned, other_key),
        Err(Error::KeyChanged)
    ));
    // A peer listener moved to another port is followed: the key, not the
    // port, is what proves it.
    let moved = Ready {
        peer_port: NonZeroU16::new(9000).unwrap(),
        ..ready
    };
    assert_eq!(link::pinned(&pinned, moved).unwrap(), moved);
}

#[test]
fn a_relayed_command_is_an_answer_unless_the_link_itself_stops() {
    let words = vec!["status".to_owned()];
    let token = Token::new(TOKEN.to_owned());
    let answers = |status: u16, error: &'static str| {
        move |seen: &Seen| {
            if seen.path == "/api/peer/hello" {
                return holder(key(1), 200)(seen);
            }
            Answer::Json(
                status,
                json!({ "error": error, "message": "m", "ran": true }),
            )
        }
    };
    let fake = Fake::start(answers(200, ""));
    let answered = fake
        .client(&key(1))
        .control(&words, None, &token, None)
        .unwrap();
    assert_eq!(answered.status, 200);
    assert_eq!(answered.body["ran"], true);
    let sent = fake
        .seen()
        .into_iter()
        .find(|seen| seen.path == "/api/control")
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&sent.body).unwrap(),
        json!({ "args": ["status"] })
    );
    for (status, error) in [
        (403, "confirm_on_computer"),
        (400, "bad_command"),
        (422, "rejected"),
    ] {
        let fake = Fake::start(answers(status, error));
        let answered = fake
            .client(&key(1))
            .control(&words, None, &token, None)
            .unwrap();
        assert_eq!(
            (answered.status, answered.body["error"].as_str()),
            (status, Some(error))
        );
    }
    let fake = Fake::start(answers(403, "needs_approval"));
    let refused = fake
        .client(&key(1))
        .control(&words, None, &token, None)
        .unwrap_err();
    assert!(matches!(refused, Error::NeedsApproval), "{refused:?}");
    let fake = Fake::start(answers(403, "terminal_secret"));
    let refused = fake
        .client(&key(1))
        .control(&words, None, &token, None)
        .unwrap_err();
    assert!(matches!(refused, Error::SecretRefused), "{refused:?}");
    let fake = Fake::start(answers(401, ""));
    let refused = fake
        .client(&key(1))
        .control(&words, None, &token, None)
        .unwrap_err();
    assert!(matches!(refused, Error::Unauthorized), "{refused:?}");
}
