//! Typed peer source tests over a real loopback HTTP server with Ed25519
//! nonce verification: sanitization, bounds, secret headers on writes,
//! cancellation, and wrong-key refusal.
use crate::remote::{
    peer::{
        Error,
        link::Client,
        secret::Secret,
        source::{self, TaskAction},
        store::Token,
    },
    peer_identity,
};
use ed25519_dalek::SigningKey;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    num::NonZeroU16,
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::JoinHandle,
    time::Duration,
};

const TOKEN: &str = "peer-token-0123456789abcdef";
const SECRET: &str = "terminal-secret-0123456789";

#[derive(Clone, Debug)]
struct Seen {
    body: String,
    headers: Vec<(String, String)>,
    path: String,
}

impl Seen {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

struct MockPeer {
    port: NonZeroU16,
    seen: Arc<Mutex<Vec<Seen>>>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for MockPeer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let _ = TcpStream::connect(("127.0.0.1", self.port.get()));
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl MockPeer {
    fn start(key: SigningKey) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap();
        let seen = Arc::new(Mutex::new(Vec::new()));
        let stop = Arc::new(AtomicBool::new(false));
        let thread = std::thread::spawn({
            let (seen, stop) = (seen.clone(), stop.clone());
            move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    let Ok(mut stream) = stream else { continue };
                    let Some(req) = read_req(&mut stream) else {
                        continue;
                    };
                    seen.lock().unwrap().push(req.clone());
                    let body = if req.path == "/api/peer/hello" {
                        let parsed: Value = serde_json::from_str(&req.body).unwrap();
                        let nonce =
                            peer_identity::from_hex::<32>(parsed["nonce"].as_str().unwrap())
                                .unwrap();
                        let sig = peer_identity::sign(&key, &nonce);
                        json!({ "signature": peer_identity::hex(&sig) })
                    } else {
                        route_answer(&req.path)
                    }
                    .to_string();
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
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

    fn client(&self, key: &SigningKey) -> Client {
        Client::new(
            self.port,
            *key.verifying_key().as_bytes(),
            Duration::from_secs(2),
        )
    }

    fn seen(&self) -> Vec<Seen> {
        self.seen.lock().unwrap().clone()
    }
}

fn route_answer(path: &str) -> Value {
    match path {
        "/api/health" => json!({
            "cpu": 12.5,
            "memory": { "used": 1024, "total": 4096, "percent": 25.0 },
            "disk": { "available": 2048, "total": 8192, "percent": 75.0 },
            "cores": 8,
            "load": [1.25, 0.75, 0.5],
            "uptime": 3600
        }),
        "/api/overview" => json!({
            "device": "box\n1",
            "phone_cleanup": "confirm_on_phone",
            "login": "waiting",
            "usage": {
                "providers": [{
                    "name": "claude",
                    "plan": "pro",
                    "windows": [{ "title": "5h", "used": 42.5 }]
                }]
            }
        }),
        "/api/pr" => json!({
            "allow_merge": true,
            "number": 99,
            "title": "Add\npeer\tsource",
            "state": "OPEN",
            "head": "feat/x",
            "head_oid": "0123456789abcdef0123456789abcdef01234567",
            "base": "develop",
            "mergeable": true,
            "merge_methods": ["squash", "merge"],
            "checks": [{ "name": "ci", "outcome": "passed" }]
        }),
        "/api/tasks" => json!({
            "tasks": [{
                "id": 7,
                "root_id": 7,
                "parent_id": null,
                "depth": 0,
                "title": "Ship\x07it",
                "role": "dev",
                "kind": "claude",
                "profile": "default",
                "state": "awaiting_approval",
                "paused": false,
                "retried": false
            }],
            "trees": {
                "7": {
                    "root": 7,
                    "paused": false,
                    "limits": {
                        "max_running": 2,
                        "max_total": 6,
                        "max_depth": 2,
                        "allowed_kinds": ["claude"],
                        "allowed_profiles": ["default"],
                        "budget_micro_usd": 5000000
                    }
                }
            },
            "defaults": {
                "profiles": [
                    { "name": "default", "disabled": false },
                    { "name": "alt", "disabled": false },
                    { "name": "old", "disabled": true }
                ]
            }
        }),
        "/api/cleanup" => json!({
            "setting": "confirm_on_phone",
            "scan": { "id": 12, "window": "42" },
            "state": { "state": "scanning", "step": null },
            "lines": [
                { "id": 0, "group": "caches", "name": "target\n", "size": { "bytes": 1024, "exact": true }, "phone": true, "ticked": true },
                { "id": 1, "group": "system", "name": "apt", "size": { "bytes": 2048, "exact": false }, "phone": false, "ticked": false }
            ]
        }),
        "/api/agents" => json!({
            "agents": [{
                "pane_id": "p1",
                "host_id": "local",
                "label": "Claude\nMain",
                "title": "Coding"
            }]
        }),
        "/api/claude/commands" => json!({
            "version": "0123456789abcdef",
            "groups": [{
                "id": "mods",
                "label": "/mods",
                "prefix": "/mods",
                "rows": [{
                    "id": "mods-status",
                    "label": "Status",
                    "section": "General",
                    "template": "/mods status",
                    "danger": "confirm",
                    "idle_only": true,
                    "slots": []
                }]
            }]
        }),
        "/api/claude/commands/preview" => json!({
            "danger": "confirm",
            "host": "box-1",
            "host_id": "local",
            "idle_only": true,
            "tab": "Tab 1",
            "text": "/mods status",
            "token": "0123456789abcdef0123456789abcdef"
        }),
        _ => json!({ "ok": true }),
    }
}

fn read_req(stream: &mut TcpStream) -> Option<Seen> {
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
        let (k, v) = line.split_once(':')?;
        headers.push((k.trim().to_owned(), v.trim().to_owned()));
    }
    let len = headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("content-length"))
        .and_then(|(_, v)| v.parse::<usize>().ok())
        .unwrap_or(0);
    let mut body = vec![0; len];
    reader.read_exact(&mut body).ok()?;
    Some(Seen {
        body: String::from_utf8_lossy(&body).into_owned(),
        headers,
        path,
    })
}

#[test]
fn reads_sanitize_and_writes_require_secret_and_exact_routes() {
    let key = SigningKey::from_bytes(&[7u8; 32]);
    let mock = MockPeer::start(key.clone());
    let client = mock.client(&key);
    let token = Token::new(TOKEN.to_owned());
    let secret = Secret::parse(SECRET).unwrap();
    let cancelled = AtomicBool::new(false);

    let health = source::fetch_health(&client, &token, &cancelled).unwrap();
    assert_eq!(health.cpu, Some(12.5));
    assert_eq!(health.memory_percent, Some(25.0));
    assert_eq!(health.disk_percent, Some(75.0));
    assert_eq!(health.cores, Some(8));
    assert_eq!(health.load, Some([1.25, 0.75, 0.5]));
    assert_eq!(health.uptime_secs, Some(3600));

    let overview = source::fetch_overview(&client, &token, &cancelled).unwrap();
    assert_eq!(overview.device, "box 1");
    assert_eq!(overview.phone_cleanup, "confirm_on_phone");
    assert!(overview.login_waiting);
    assert_eq!(overview.usage.len(), 1);
    assert_eq!(overview.usage[0].provider, "claude");
    assert_eq!(overview.usage[0].window_title, "5h");
    assert_eq!(overview.usage[0].used_percent, Some(42.5));

    let pr = source::fetch_pr(&client, &token, &cancelled)
        .unwrap()
        .unwrap();
    assert_eq!(pr.number, 99);
    assert_eq!(pr.title, "Add peer source");
    assert!(pr.allow_merge);
    assert!(pr.mergeable);
    assert_eq!(pr.merge_methods, vec!["squash", "merge"]);
    assert_eq!(pr.head_oid.len(), 40);

    let tasks = source::fetch_tasks(&client, &token, Some(&secret), &cancelled).unwrap();
    assert_eq!(tasks.tasks[0].id, 7);
    assert_eq!(tasks.tasks[0].title, "Ship it");
    assert!(tasks.tasks[0].waiting_approval());
    assert_eq!(tasks.profiles, vec!["default", "alt"]);
    let was = tasks.limits_by_root.get(&7).unwrap().clone();
    let mut raised = was.clone();
    raised.max_running += 1;
    raised.max_total += 2;

    let cleanup = source::fetch_cleanup(&client, &token, Some(&secret), &cancelled).unwrap();
    assert_eq!(cleanup.setting, "confirm_on_phone");
    assert_eq!(
        cleanup.scan,
        Some(source::PeerCleanupScan {
            id: 12,
            window: "42".into(),
        })
    );
    assert_eq!(cleanup.state, "scanning");
    assert_eq!(cleanup.items[0].name, "target ");
    assert!(cleanup.items[0].phone);
    assert!(cleanup.items[0].ticked);
    assert!(!cleanup.items[1].phone);
    assert_eq!(cleanup.total_bytes, 3072);

    let agents = source::fetch_agents(&client, &token, &cancelled).unwrap();
    assert_eq!(agents.len(), 1);
    assert_eq!(agents[0].pane_id, "p1");
    assert_eq!(agents[0].label, "Claude Main");

    let cmds = source::fetch_claude_commands(&client, &token, Some(&secret), &cancelled).unwrap();
    assert_eq!(cmds[0].id, "mods-status");
    assert_eq!(cmds[0].group_id, "mods");
    assert!(!cmds[0].has_slots);

    let preview = source::claude_command_preview(
        &client,
        &token,
        &secret,
        source::ClaudePreviewRequest {
            id: "mods-status",
            slots: &[],
            pane_id: "p1",
            host_id: Some("local"),
        },
        &cancelled,
    )
    .unwrap();
    assert_eq!(preview.text, "/mods status");
    assert_eq!(preview.tab, "Tab 1");
    assert!(matches!(
        source::claude_command_send(&client, &token, &secret, "short", true, &cancelled),
        Err(Error::Refused { status: 400 })
    ));

    source::cleanup_open(&client, &token, &cancelled).unwrap();
    let scan = cleanup.scan.as_ref().unwrap();
    assert!(matches!(
        source::cleanup_remove(&client, &token, &secret, scan, &[], &cancelled),
        Err(Error::Refused { status: 400 })
    ));

    source::send_task_action(
        &client,
        &token,
        &secret,
        &TaskAction::Cancel { id: 7 },
        &cancelled,
    )
    .unwrap();
    source::send_task_action(
        &client,
        &token,
        &secret,
        &TaskAction::Limits {
            id: 7,
            was: was.clone(),
            limits: raised.clone(),
        },
        &cancelled,
    )
    .unwrap();
    source::send_task_action(
        &client,
        &token,
        &secret,
        &TaskAction::Profile {
            id: 7,
            profile: "alt".to_owned(),
        },
        &cancelled,
    )
    .unwrap();
    assert!(matches!(
        source::send_task_action(
            &client,
            &token,
            &secret,
            &TaskAction::Approve { id: 0 },
            &cancelled,
        ),
        Err(Error::Refused { status: 400 })
    ));
    assert!(matches!(
        source::send_task_action(
            &client,
            &token,
            &secret,
            &TaskAction::Profile {
                id: 7,
                profile: "bad profile!".to_owned(),
            },
            &cancelled,
        ),
        Err(Error::Refused { status: 400 })
    ));
    source::cleanup_remove(&client, &token, &secret, scan, &[0], &cancelled).unwrap();
    source::claude_command_send(&client, &token, &secret, &preview.token, true, &cancelled)
        .unwrap();
    assert!(matches!(
        source::pr_merge(&client, &token, "not-a-sha", "squash", &cancelled),
        Err(Error::Refused { status: 400 })
    ));
    source::pr_merge(&client, &token, &pr.head_oid, "squash", &cancelled).unwrap();

    let seen = mock.seen();
    for expected in [
        "/api/tasks",
        "/api/tasks/7/cancel",
        "/api/tasks/7/limits",
        "/api/tasks/7/profile",
        "/api/cleanup",
        "/api/cleanup/remove",
        "/api/claude/commands",
        "/api/claude/commands/preview",
        "/api/claude/commands/send",
    ] {
        let req = seen.iter().find(|s| s.path == expected).unwrap();
        assert_eq!(req.header("x-ofa-terminal-secret"), Some(SECRET));
        assert_eq!(
            req.header("authorization"),
            Some(format!("Bearer {TOKEN}").as_str())
        );
    }
    let merge_req = seen.iter().find(|s| s.path == "/api/pr/merge").unwrap();
    assert_eq!(
        merge_req.header("authorization"),
        Some(format!("Bearer {TOKEN}").as_str())
    );
    let merge_body: Value = serde_json::from_str(&merge_req.body).unwrap();
    assert_eq!(merge_body["head"], pr.head_oid);
    assert_eq!(merge_body["method"], "squash");
    let limits_req = seen
        .iter()
        .find(|s| s.path == "/api/tasks/7/limits")
        .unwrap();
    let limits_body: Value = serde_json::from_str(&limits_req.body).unwrap();
    assert_eq!(limits_body["was"]["max_running"], 2);
    assert_eq!(limits_body["limits"]["max_running"], 3);
    assert_eq!(limits_body["limits"]["max_total"], 8);

    let send_req = seen
        .iter()
        .find(|s| s.path == "/api/claude/commands/send")
        .unwrap();
    let send_body: Value = serde_json::from_str(&send_req.body).unwrap();
    assert_eq!(send_body["token"], preview.token);
    assert_eq!(send_body["confirmed"], true);

    let rm_req = seen
        .iter()
        .find(|s| s.path == "/api/cleanup/remove")
        .unwrap();
    let rm_body: Value = serde_json::from_str(&rm_req.body).unwrap();
    assert_eq!(rm_body["scan"], 12);
    assert_eq!(rm_body["window"], "42");
    assert_eq!(rm_body["ids"], json!([0]));
    assert!(seen.iter().any(|s| s.path == "/api/cleanup/open"));

    assert!(source::format_confirm("box\n1", "Cancel\ttask").contains("box 1: Cancel task"));
}

#[test]
fn cancellation_and_wrong_key_fail_closed() {
    let server_key = SigningKey::from_bytes(&[9u8; 32]);
    let wrong_key = SigningKey::from_bytes(&[10u8; 32]);
    let mock = MockPeer::start(server_key);
    let client = mock.client(&wrong_key);
    let token = Token::new(TOKEN.to_owned());

    let cancelled = AtomicBool::new(true);
    assert!(matches!(
        source::fetch_health(&client, &token, &cancelled),
        Err(Error::Cancelled)
    ));
    assert!(mock.seen().is_empty());

    let active = AtomicBool::new(false);
    assert!(matches!(
        source::fetch_health(&client, &token, &active),
        Err(Error::BadProof)
    ));
    // Only the failed hello reached the server — never the token.
    assert!(mock.seen().iter().all(|s| s.path == "/api/peer/hello"));
}
