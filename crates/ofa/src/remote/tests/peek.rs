//! `POST /api/agents/peek`: the gate and checks, host-aware targets, and the
//! reads behind them: one deadline, a stop per endpoint, a reply cap, and
//! `known`. The backend stands in for the window's resolve; on Unix a fake
//! daemon answers `pane.read` on a real socket.
use super::terminal::{LAN, open, request};
use crate::agent_peek::{self, Cache, Peek};
use crate::remote::{
    api::{Api, Backend, Failure},
    config::Settings,
    devices::Store,
    http::Method,
    peek::{self, Asked, Entry, MAX_REPLY, Resolved, Target, Unavailable, Via},
    pump::peek::{refusal, via},
    terminal::{Input, Screen},
};
use crate::{controls::Command, navigation::OwnedNavigationTarget};
use herdr_client::ConnectTarget;
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr},
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const PATH: &str = "/api/agents/peek";

/// The window as the route sees it: hosts by id, each with the API socket
/// its agents are read through (or `None` over SSH) and the panes it lists.
#[derive(Default)]
struct Hosts {
    hosts: Vec<(&'static str, Option<PathBuf>, Vec<&'static str>)>,
    asked: Mutex<Vec<Vec<Entry>>>,
}

impl Hosts {
    fn target(id: &str, socket: Option<&PathBuf>) -> Target {
        Target {
            boot_id: "boot".to_owned(),
            endpoint_id: id.to_owned(),
            via: socket.map_or(Via::Remote, |socket| Via::LocalSocket(socket.clone())),
        }
    }
}

impl Backend for Hosts {
    fn peek_targets(&self, entries: &[Entry]) -> Result<Vec<Resolved>, Failure> {
        self.asked.lock().unwrap().push(entries.to_vec());
        Ok(entries
            .iter()
            .map(|entry| {
                let listing = self.hosts.iter().filter(|(id, _, panes)| {
                    panes.contains(&entry.pane_id.as_str())
                        && entry.host_id.as_deref().is_none_or(|host| host == *id)
                });
                let found: Vec<_> = listing.collect();
                match found.as_slice() {
                    [(id, socket, _)] => Ok(Self::target(id, socket.as_ref())),
                    _ if entry.host_id.is_some() => Err(refusal(0)),
                    held => Err(refusal(held.len())),
                }
            })
            .collect())
    }
    unused_calls!();
}

/// A backend that leaves `peek_targets` to the trait's default.
struct Older;

impl Backend for Older {
    unused_calls!();
}

/// The methods every backend must answer, which these tests never reach.
macro_rules! unused_calls {
    () => {
        fn agents(&self) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn decide(&self, _: &[i64], _: bool) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn overview(&self) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn queue(&self) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn stop(&self) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn screen(&self, _: Option<&str>, _: bool) -> Result<Option<Screen>, Failure> {
            Ok(None)
        }
        fn type_in(&self, _: Input, _: Option<String>) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn focus(&self, _: OwnedNavigationTarget) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn run(&self, _: Command) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn scroll(&self, _: i16) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn click(&self, _: u16, _: u32, _: &str, _: &str, _: bool) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn refresh_usage(&self) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn ports(&self) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn send_image(&self, _: crate::remote::api::Image) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn paste_file(&self, _: PathBuf, _: Option<String>) -> Result<Value, Failure> {
            Ok(json!({}))
        }
        fn switch_profile(&self, _: &str) -> Result<Value, Failure> {
            Ok(json!({}))
        }
    };
}
use unused_calls;

struct Phone {
    api: Api,
    token: Option<String>,
    _dir: tempfile::TempDir,
}

fn phone(backend: Arc<dyn Backend>, settings: Settings) -> Phone {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let api = Api::new(settings, store.clone(), backend);
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let body = json!({ "code": code.digits, "name": "Phone" });
    let paired = api.handle(
        &request(Method::Post, "/api/pair", None, Some(&body)),
        now,
        0,
    );
    let paired: Value = serde_json::from_slice(&paired.body).unwrap();
    Phone {
        api,
        token: paired["token"].as_str().map(str::to_owned),
        _dir: dir,
    }
}

fn local() -> Settings {
    open(IpAddr::V4(Ipv4Addr::LOCALHOST))
}

impl Phone {
    fn send(&self, method: Method, body: Option<&Value>) -> (u16, Value) {
        let response = self.api.handle(
            &request(method, PATH, self.token.as_deref(), body),
            Instant::now(),
            0,
        );
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    fn peek(&self, panes: Value) -> (u16, Value) {
        self.send(Method::Post, Some(&json!({ "panes": panes })))
    }
}

#[test]
fn get_is_refused() {
    let phone = phone(Arc::new(Hosts::default()), local());
    assert_eq!(phone.send(Method::Get, None).0, 405);
}

#[test]
fn it_needs_a_token_and_the_terminal_gate() {
    let mut unpaired = phone(Arc::new(Hosts::default()), local());
    unpaired.token = None;
    assert_eq!(unpaired.peek(json!([{ "pane_id": "p1" }])).0, 401);

    let off = phone(Arc::new(Hosts::default()), Settings::default());
    let (status, body) = off.peek(json!([{ "pane_id": "p1" }]));
    assert_eq!((status, &body["error"]), (403, &json!("terminal_disabled")));

    let lan = phone(Arc::new(Hosts::default()), open(LAN));
    let (status, body) = lan.peek(json!([{ "pane_id": "p1" }]));
    assert_eq!((status, &body["error"]), (403, &json!("terminal_network")));
}

#[test]
fn the_gate_comes_before_the_body() {
    let lan = phone(Arc::new(Hosts::default()), open(LAN));
    let (status, body) = lan.send(Method::Post, Some(&json!({ "panes": "nonsense" })));
    assert_eq!((status, &body["error"]), (403, &json!("terminal_network")));
}

#[test]
fn too_many_panes_or_a_bad_id_is_a_bad_request() {
    let hosts = Arc::new(Hosts::default());
    let phone = phone(hosts.clone(), local());
    let thirteen: Vec<Value> = (0..13)
        .map(|i| json!({ "pane_id": format!("p{i}") }))
        .collect();
    for panes in [
        json!(thirteen),
        json!([]),
        json!([{ "pane_id": "p 1" }]),
        json!([{ "pane_id": "" }]),
        json!([{ "pane_id": "p1", "host_id": 7 }]),
        json!([{ "pane_id": "p1", "known": 7 }]),
        json!([{ "pane_id": "p1", "known": "1".repeat(21) }]),
        json!(["p1"]),
    ] {
        assert_eq!(phone.peek(panes.clone()).0, 400, "{panes}");
    }
    assert!(hosts.asked.lock().unwrap().is_empty());
}

#[test]
fn the_default_backend_gives_no_previews() {
    let phone = phone(Arc::new(Older), local());
    let (status, body) = phone.peek(json!([{ "pane_id": "p1" }]));
    assert_eq!((status, &body["error"]), (504, &json!("unavailable")));
}

#[test]
fn a_remote_host_or_an_unlisted_pane_is_status_only() {
    let hosts = Hosts {
        hosts: vec![("ssh", None, vec!["p1"])],
        ..Hosts::default()
    };
    let phone = phone(Arc::new(hosts), local());
    let (status, body) = phone.peek(json!([
        { "pane_id": "p1", "host_id": "ssh" },
        { "pane_id": "p9" },
    ]));
    assert_eq!(status, 200);
    assert_eq!(
        body["panes"],
        json!([
            { "pane_id": "p1", "host_id": "ssh", "unavailable": "remote_host" },
            { "pane_id": "p9", "unavailable": "gone" },
        ])
    );
}

#[test]
fn ssh_and_wsl_are_remote_and_only_the_standard_socket_name_is_read() {
    let ssh = ConnectTarget::Ssh {
        target: "box".to_owned(),
        session: "default".to_owned(),
    };
    assert_eq!(via(&ssh), Ok(Via::Remote));
    let standard = ConnectTarget::Socket(PathBuf::from("/run/h/herdr-client.sock"));
    assert_eq!(
        via(&standard),
        Ok(Via::LocalSocket(PathBuf::from("/run/h/herdr.sock")))
    );
    let odd = ConnectTarget::Socket(PathBuf::from("/run/h/odd.sock"));
    assert_eq!(via(&odd), Err(Unavailable::NoSocket));
}

#[test]
fn a_pane_listed_on_two_hosts_needs_a_host() {
    assert_eq!(refusal(2), Unavailable::Ambiguous);
    assert_eq!(refusal(1), Unavailable::Gone);
    assert_eq!(refusal(0), Unavailable::Gone);
}

fn asked(pane_id: &str, known: Option<String>) -> Asked {
    Asked {
        entry: Entry {
            host_id: None,
            pane_id: pane_id.to_owned(),
        },
        known,
    }
}

fn on(endpoint_id: &str) -> Resolved {
    Ok(Target {
        boot_id: "boot".to_owned(),
        endpoint_id: endpoint_id.to_owned(),
        via: Via::LocalSocket(PathBuf::from(format!("/run/{endpoint_id}.sock"))),
    })
}

fn rows(rows: &[&str]) -> Peek {
    Peek {
        rev: 7,
        rows: rows.iter().map(|row| (*row).to_owned()).collect(),
    }
}

#[test]
fn past_the_deadline_the_rest_is_deferred_without_reading() {
    let mut reads = 0;
    let panes = peek::peek_all(
        &[asked("p1", None), asked("p2", None)],
        vec![on("a"), on("b")],
        &Cache::default(),
        Instant::now(),
        |_: &Path, _: &str, _| {
            reads += 1;
            Ok(rows(&["x"]))
        },
    );
    assert_eq!(reads, 0);
    assert!(panes.iter().all(|pane| pane["deferred"] == json!(true)));
}

/// A read as the real one behaves against a daemon that never answers: it
/// waits out the time it was given, then gives up.
fn hangs(within: Instant) -> agent_peek::Result<Peek> {
    std::thread::sleep(within.saturating_duration_since(Instant::now()));
    Err(agent_peek::Error::Deadline)
}

#[test]
fn a_hung_or_unreachable_endpoint_is_not_tried_again_and_the_others_go_on() {
    let started = Instant::now();
    let mut read_from = Vec::new();
    let panes = peek::peek_all(
        &[
            asked("p1", None),
            asked("p2", None),
            asked("p3", None),
            asked("p4", None),
            asked("p5", None),
        ],
        vec![on("hung"), on("hung"), on("down"), on("down"), on("up")],
        &Cache::default(),
        started + peek::DEADLINE,
        |socket: &Path, pane: &str, within| {
            read_from.push(pane.to_owned());
            assert!(within <= Instant::now() + peek::PER_READ);
            match socket.to_str() {
                Some("/run/hung.sock") => hangs(within),
                Some("/run/down.sock") => Err(agent_peek::Error::Io(std::io::Error::from(
                    std::io::ErrorKind::ConnectionRefused,
                ))),
                _ => Ok(rows(&["fine"])),
            }
        },
    );
    // One read's time went to the hung daemon, not the whole request's.
    assert!(started.elapsed() < peek::DEADLINE - peek::PER_READ);
    assert_eq!(read_from, ["p1", "p3", "p5"]);
    let shown: Vec<_> = panes
        .iter()
        .map(|pane| {
            pane.get("deferred")
                .or(pane.get("unavailable"))
                .or(pane.get("rows"))
                .cloned()
        })
        .collect();
    assert_eq!(
        shown,
        [
            Some(json!("failed")),
            Some(json!("failed")),
            Some(json!("failed")),
            Some(json!("failed")),
            Some(json!(["fine"])),
        ]
    );
}

#[test]
fn a_read_cut_off_by_the_request_deadline_is_deferred() {
    let panes = peek::peek_all(
        &[asked("p1", None), asked("p2", None)],
        vec![on("a"), on("a")],
        &Cache::default(),
        Instant::now() + Duration::from_millis(50),
        |_: &Path, _: &str, within| hangs(within),
    );
    assert_eq!(panes[0]["deferred"], json!(true));
    assert_eq!(panes[1]["deferred"], json!(true));
}

#[test]
fn a_fresh_cached_preview_is_shown_past_the_deadline() {
    let cache = Cache::default();
    let key = agent_peek::Key {
        boot_id: "boot".to_owned(),
        endpoint_id: "a".to_owned(),
        pane_id: "p1".to_owned(),
    };
    cache.insert(key, rows(&["cached"]), Instant::now());
    let panes = peek::peek_all(
        &[asked("p1", None)],
        vec![on("a")],
        &cache,
        Instant::now(),
        |_: &Path, _: &str, _| unreachable!("the cache answers"),
    );
    assert_eq!(panes[0]["rows"], json!(["cached"]));
}

#[test]
fn a_daemon_refusal_is_said_per_pane() {
    let panes = peek::peek_all(
        &[asked("p1", None), asked("p2", None)],
        vec![on("a"), on("a")],
        &Cache::default(),
        Instant::now() + Duration::from_secs(30),
        |_: &Path, pane: &str, _| match pane {
            "p1" => Err(agent_peek::Error::Daemon {
                code: "pane_not_found".to_owned(),
                message: String::new(),
            }),
            _ => Ok(rows(&["still read"])),
        },
    );
    assert_eq!(panes[0]["unavailable"], "gone");
    assert_eq!(panes[1]["rows"], json!(["still read"]));
}

#[test]
fn the_rows_stay_within_the_reply_cap() {
    let full = "x".repeat(128);
    let screen: Vec<&str> = (0..16).map(|_| full.as_str()).collect();
    // Twelve full panes, the most a phone may ask, fit; one more does not.
    let asked: Vec<Asked> = (0..13).map(|i| asked(&format!("p{i}"), None)).collect();
    let resolved = (0..13).map(|i| on(&format!("e{i}"))).collect();
    let panes = peek::peek_all(
        &asked,
        resolved,
        &Cache::default(),
        Instant::now() + Duration::from_secs(30),
        |_: &Path, _: &str, _| Ok(rows(&screen)),
    );
    let bytes: usize = panes
        .iter()
        .filter_map(|pane| pane["rows"].as_array())
        .flatten()
        .filter_map(Value::as_str)
        .map(str::len)
        .sum();
    assert_eq!(bytes, MAX_REPLY);
    assert!(panes[..12].iter().all(|pane| pane["rows"].is_array()));
    assert_eq!(panes[12]["deferred"], json!(true));
    assert!(panes[12].get("rows").is_none());
}

#[test]
fn a_known_rev_is_unchanged_and_rev_is_a_string() {
    let panes = peek::peek_all(
        &[
            asked("p1", Some("7".to_owned())),
            asked("p2", Some("8".to_owned())),
        ],
        vec![on("a"), on("a")],
        &Cache::default(),
        Instant::now() + Duration::from_secs(30),
        |_: &Path, _: &str, _| {
            Ok(Peek {
                rev: u64::MAX,
                ..rows(&["x"])
            })
        },
    );
    assert_eq!(panes[0]["rev"], json!(u64::MAX.to_string()));
    assert_eq!(panes[1]["rows"], json!(["x"]));
    let panes = peek::peek_all(
        &[asked("p1", Some(u64::MAX.to_string()))],
        vec![on("a")],
        &Cache::default(),
        Instant::now() + Duration::from_secs(30),
        |_: &Path, _: &str, _| {
            Ok(Peek {
                rev: u64::MAX,
                ..rows(&["x"])
            })
        },
    );
    assert_eq!(
        panes[0],
        json!({ "pane_id": "p1", "rev": u64::MAX.to_string(), "unchanged": true })
    );
}

/// A fake daemon's API socket that answers `served` reads with `text_for`
/// the pane asked, then stops.
#[cfg(unix)]
struct Daemon {
    dir: tempfile::TempDir,
    served: std::thread::JoinHandle<Vec<String>>,
}

#[cfg(unix)]
impl Daemon {
    /// Stops waiting for a read after [`Daemon::PATIENCE`], so a test that
    /// reads less than it expects fails on its assertion instead of hanging.
    const PATIENCE: Duration = Duration::from_secs(5);

    fn new(served: usize, text_for: fn(&str) -> String) -> Self {
        use std::io::{BufRead, Write};
        let dir = tempfile::tempdir().unwrap();
        let listener =
            std::os::unix::net::UnixListener::bind(dir.path().join("herdr.sock")).unwrap();
        listener.set_nonblocking(true).unwrap();
        let served = std::thread::spawn(move || {
            let until = Instant::now() + Self::PATIENCE;
            let mut asked_for = Vec::new();
            while asked_for.len() < served && Instant::now() < until {
                let mut stream = match listener.accept() {
                    Ok((stream, _)) => stream,
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(2));
                        continue;
                    }
                    Err(error) => panic!("{error}"),
                };
                stream.set_nonblocking(false).unwrap();
                stream.set_read_timeout(Some(Self::PATIENCE)).unwrap();
                let mut line = String::new();
                std::io::BufReader::new(&stream)
                    .read_line(&mut line)
                    .unwrap();
                let asked: Value = serde_json::from_str(&line).unwrap();
                let pane = asked["params"]["pane_id"].as_str().unwrap().to_owned();
                let text = text_for(&pane);
                let reply = json!({ "id": asked["id"], "result": { "read": { "text": text } } });
                let _ = stream.write_all(format!("{reply}\n").as_bytes());
                asked_for.push(pane);
            }
            asked_for
        });
        Self { dir, served }
    }

    fn socket(&self) -> PathBuf {
        self.dir.path().join("herdr.sock")
    }

    /// The panes it was asked for, in order.
    fn asked(self) -> Vec<String> {
        self.served.join().unwrap()
    }
}

#[cfg(unix)]
#[test]
fn the_same_pane_id_on_two_hosts_is_read_where_the_phone_says() {
    let a = Daemon::new(1, |pane| format!("host a {pane}\n"));
    let b = Daemon::new(1, |pane| format!("host b {pane}\n"));
    let hosts = Hosts {
        hosts: vec![
            ("a", Some(a.socket()), vec!["p1"]),
            ("b", Some(b.socket()), vec!["p1"]),
        ],
        ..Hosts::default()
    };
    let phone = phone(Arc::new(hosts), local());
    let (status, body) = phone.peek(json!([
        { "pane_id": "p1" },
        { "pane_id": "p1", "host_id": "b" },
        { "pane_id": "p1", "host_id": "a" },
    ]));
    assert_eq!(status, 200);
    let panes = &body["panes"];
    assert_eq!(panes[0]["unavailable"], "ambiguous");
    assert_eq!(panes[1]["host_id"], "b");
    assert_eq!(panes[1]["rows"], json!(["host b p1"]));
    assert_eq!(panes[2]["rows"], json!(["host a p1"]));
    assert!(panes[1]["rev"].is_string());
    assert_eq!(a.asked(), ["p1"]);
    assert_eq!(b.asked(), ["p1"]);
}

#[cfg(unix)]
#[test]
fn a_repeat_within_the_cache_is_unchanged_without_a_second_read() {
    let daemon = Daemon::new(1, |_| "Working on it\n".to_owned());
    let hosts = Hosts {
        hosts: vec![("a", Some(daemon.socket()), vec!["p1"])],
        ..Hosts::default()
    };
    let phone = phone(Arc::new(hosts), local());
    let (_, first) = phone.peek(json!([{ "pane_id": "p1" }]));
    let rev = first["panes"][0]["rev"].clone();
    assert_eq!(first["panes"][0]["rows"], json!(["Working on it"]));
    let (status, again) = phone.peek(json!([{ "pane_id": "p1", "known": rev }]));
    assert_eq!(status, 200);
    assert_eq!(
        again["panes"],
        json!([{ "pane_id": "p1", "rev": rev, "unchanged": true }])
    );
    assert_eq!(daemon.asked(), ["p1"]);
}
