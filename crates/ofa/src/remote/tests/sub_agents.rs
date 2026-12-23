//! `POST /api/claude/sub_agents`: the route's method, secret and bounds, the
//! answer per pane, and the cache of each pane's last read.
use super::api::{HOST, Stub, request};
use crate::claude_session::{
    Root,
    activity::{self, Job, State},
    locate::ConfigOrigin,
};
use crate::remote::{
    api::Api,
    config::Settings,
    devices::Store,
    devloop::sub_agents::{Held, MAX_HELD, MAX_PANES, answer, panes},
    http::Method,
};
use serde_json::{Value, json};
use std::{
    path::PathBuf,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const SECRET: &str = "secret-key-for-sub-agents";
const SESSION: &str = "1b57a8cc-07d5-44f6-a964-35e5af9cd2da";
const PATH: &str = "/api/claude/sub_agents";

fn phone() -> (Api, Arc<Stub>, String, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let stub = Arc::new(Stub::default());
    let settings = Settings::parse(&format!(
        "enabled = true\nallow_terminal = true\nterminal_secret = \"{SECRET}\""
    ))
    .unwrap();
    let api = Api::new(settings, store.clone(), stub.clone());
    let code = store.begin_pairing(Instant::now()).unwrap();
    let body = json!({ "code": code.digits, "name": "Phone" }).to_string();
    let paired = api.handle(
        &request(Method::Post, "/api/pair", HOST, None, Some(&body)),
        Instant::now(),
        1_700_000_000,
    );
    let paired: Value = serde_json::from_slice(&paired.body).unwrap();
    let token = paired["token"].as_str().unwrap().to_owned();
    (api, stub, token, dir)
}

fn call(api: &Api, token: &str, method: Method, body: Option<&str>, secret: Option<&str>) -> u16 {
    let mut req = request(method, PATH, HOST, Some(token), body);
    if let Some(secret) = secret {
        req.headers
            .push(("x-ofa-terminal-secret".to_owned(), secret.to_owned()));
    }
    api.handle(&req, Instant::now(), 1_700_000_000).status
}

#[test]
fn the_route_is_post_only_behind_the_secret() {
    let (api, stub, token, _dir) = phone();
    assert_eq!(call(&api, &token, Method::Get, None, Some(SECRET)), 405);
    let body = r#"{"panes":["p1","p1","","p2"]}"#;
    assert_eq!(call(&api, &token, Method::Post, Some(body), None), 403);
    assert_eq!(
        call(&api, &token, Method::Post, Some(body), Some("wrong")),
        403
    );
    assert_eq!(
        call(
            &api,
            &token,
            Method::Post,
            Some(r#"{"pane":"p1"}"#),
            Some(SECRET)
        ),
        400
    );
    assert_eq!(
        call(&api, &token, Method::Post, Some(body), Some(SECRET)),
        200
    );
    let calls = stub.calls.lock().unwrap();
    assert!(
        calls
            .iter()
            .any(|c| c == r#"devloop ClaudeSubAgents { panes: ["p1", "p2"] }"#),
        "{calls:?}"
    );
}

#[test]
fn panes_are_short_ids_each_once_at_most_sixteen() {
    let long = "x".repeat(129);
    let edge = "y".repeat(128);
    let body = json!({ "panes": ["a", "a", "", long, edge, 7, null, "b"] });
    assert_eq!(
        panes(&body).unwrap(),
        ["a".to_owned(), edge, "b".to_owned()]
    );
    // Duplicates do not use up the cap.
    let many: Vec<String> = (0..40).map(|i| format!("p{}", i / 2)).collect();
    let kept = panes(&json!({ "panes": many })).unwrap();
    assert_eq!(kept.len(), MAX_PANES);
    assert_eq!(kept[MAX_PANES - 1], format!("p{}", MAX_PANES - 1));
    assert!(panes(&json!({ "panes": "p1" })).is_none());
    assert!(panes(&json!({})).is_none());
    assert_eq!(
        panes(&json!({ "panes": [] })).unwrap(),
        Vec::<String>::new()
    );
}

/// A Claude home whose `projects` folder holds the session's transcript
/// for `/work/app`, made of `lines`.
fn claude_home(lines: &[Value]) -> (tempfile::TempDir, Vec<Root>, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let projects = dir.path().join("projects");
    let folder = projects.join(crate::teleport::claude_project_dir("/work/app"));
    std::fs::create_dir_all(&folder).unwrap();
    let transcript = folder.join(format!("{SESSION}.jsonl"));
    let mut bytes = Vec::new();
    for line in lines {
        bytes.extend_from_slice(line.to_string().as_bytes());
        bytes.push(b'\n');
    }
    std::fs::write(&transcript, bytes).unwrap();
    let roots = vec![Root {
        origin: ConfigOrigin::Default,
        path: projects,
    }];
    (dir, roots, transcript)
}

fn agent_use(id: &str, label: &str, at: &str) -> Value {
    json!({ "type": "assistant", "cwd": "/work/app", "timestamp": at,
        "message": { "content": [{ "type": "tool_use", "id": id, "name": "Agent",
            "input": { "description": label } }] } })
}

fn agent_done(id: &str, at: &str) -> Value {
    json!({ "type": "user", "timestamp": at, "message": { "content": [
        { "type": "tool_result", "tool_use_id": id, "is_error": false, "content": "r" }] } })
}

fn claude_pane(terminal: &str) -> Value {
    json!({ "pane_id": "p1", "cwd": "/work/app", "terminal_id": terminal, "agent": "claude",
        "agent_session": { "agent": "claude", "kind": "id", "value": SESSION } })
}

fn labels(answer: &Value, at: usize) -> Vec<&str> {
    answer["agents"][at]["sub_agents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|job| job["label"].as_str().unwrap())
        .collect()
}

const STARTED: &str = "2026-12-23T10:00:00Z";
const ENDED: &str = "2026-12-23T10:00:05Z";

fn unix(text: &str) -> i64 {
    chrono::DateTime::parse_from_rfc3339(text)
        .unwrap()
        .timestamp()
}

#[test]
fn each_pane_gets_its_running_and_lately_ended_sub_agents_in_order() {
    let (_dir, roots, _) = claude_home(&[
        agent_use("a1", "Done one", STARTED),
        agent_done("a1", ENDED),
        agent_use("a2", "Still running", STARTED),
    ]);
    let mut shell = claude_pane("term-2");
    shell["pane_id"] = json!("p2");
    shell["cwd"] = json!("/elsewhere");
    shell["agent"] = json!("bash");
    let infos = [
        ("p1".to_owned(), Some(claude_pane("term-1"))),
        ("p2".to_owned(), Some(shell)),
        ("gone".to_owned(), None),
    ];
    let held = Mutex::new(Held::default());
    let now = Instant::now();
    let fresh = answer(&infos, &roots, &held, now, unix(ENDED) + 600);
    assert_eq!(fresh["agents"][0]["pane_id"], "p1");
    assert_eq!(labels(&fresh, 0), ["Still running", "Done one"]);
    assert_eq!(fresh["agents"][0]["sub_agents"][1]["state"], "done");
    // Not Claude Code's, or not answered by Herdr: nothing read.
    assert_eq!(
        fresh["agents"][1],
        json!({ "pane_id": "p2", "sub_agents": [] })
    );
    assert_eq!(
        fresh["agents"][2],
        json!({ "pane_id": "gone", "sub_agents": [] })
    );
    // Ten minutes after it ended it leaves the list.
    let later = answer(&infos, &roots, &held, now, unix(ENDED) + 601);
    assert_eq!(labels(&later, 0), ["Still running"]);
}

#[test]
fn a_folder_guess_is_refused_when_another_asked_pane_shares_the_folder() {
    let (_dir, roots, _) = claude_home(&[agent_use("a1", "Docs", STARTED)]);
    let mut guess = claude_pane("term-1");
    guess.as_object_mut().unwrap().remove("agent_session");
    let mut other = guess.clone();
    other["pane_id"] = json!("p2");
    let held = Mutex::new(Held::default());
    let alone = [("p1".to_owned(), Some(guess.clone()))];
    let answered = answer(&alone, &roots, &held, Instant::now(), unix(STARTED));
    assert_eq!(labels(&answered, 0), ["Docs"]);
    let both = [
        ("p1".to_owned(), Some(guess)),
        ("p2".to_owned(), Some(other)),
    ];
    let answered = answer(&both, &roots, &held, Instant::now(), unix(STARTED));
    assert!(labels(&answered, 0).is_empty() && labels(&answered, 1).is_empty());
}

#[test]
fn an_unchanged_session_answers_from_the_cache_within_a_minute() {
    let (_dir, roots, transcript) = claude_home(&[agent_use("a1", "Docs", STARTED)]);
    let infos = [("p1".to_owned(), Some(claude_pane("term-1")))];
    let held = Mutex::new(Held::default());
    let now = Instant::now();
    assert_eq!(labels(&answer(&infos, &roots, &held, now, 0), 0), ["Docs"]);
    assert_eq!(held.lock().unwrap().len(), 1);
    // A hit: the same terminal, transcript and stamp within the minute.
    let stamp = activity::stamp(&transcript).unwrap();
    let held_jobs = |terminal: &str, at: Instant| {
        held.lock()
            .unwrap()
            .lookup("p1", terminal, &transcript, stamp, at)
    };
    assert_eq!(held_jobs("term-1", now).unwrap()[0].label, "Docs");
    // Misses: another terminal, another transcript, another stamp, a minute on.
    assert!(held_jobs("term-0", now).is_none());
    assert!(held_jobs("term-1", now + Duration::from_secs(60)).is_none());
    let other = transcript.with_file_name("other.jsonl");
    assert!(
        held.lock()
            .unwrap()
            .lookup("p1", "term-1", &other, stamp, now)
            .is_none()
    );
    std::fs::write(&transcript, "").unwrap();
    let moved = activity::stamp(&transcript).unwrap();
    assert_ne!(moved, stamp);
    assert!(
        held.lock()
            .unwrap()
            .lookup("p1", "term-1", &transcript, moved, now)
            .is_none()
    );
    // The changed session is read again, not answered from the cache.
    assert!(labels(&answer(&infos, &roots, &held, now, 0), 0).is_empty());
}

#[test]
fn answer_serves_a_held_read_for_an_unchanged_session() {
    let (_dir, roots, _) = claude_home(&[agent_use("a1", "Docs", STARTED)]);
    let info = claude_pane("term-1");
    let (located, _) = crate::sidebar::resolve(&info, None, None, &roots, false).unwrap();
    let stamp = activity::stamp(&located.transcript).unwrap();
    let now = Instant::now();
    let sentinel = Job {
        ended: None,
        label: "From the cache".into(),
        started: None,
        state: State::Running,
    };
    let mut kept = Held::default();
    kept.store(
        "p1",
        "term-1",
        &located.transcript,
        stamp,
        now,
        vec![sentinel],
    );
    let held = Mutex::new(kept);
    let infos = [("p1".to_owned(), Some(info))];
    assert_eq!(
        labels(&answer(&infos, &roots, &held, now, 0), 0),
        ["From the cache"]
    );
    // Another terminal in the pane reads the session itself.
    let infos = [("p1".to_owned(), Some(claude_pane("term-2")))];
    assert_eq!(labels(&answer(&infos, &roots, &held, now, 0), 0), ["Docs"]);
}

#[test]
fn the_cache_keeps_sixteen_panes_evicting_the_oldest_read() {
    let (_dir, _, transcript) = claude_home(&[]);
    let stamp = activity::stamp(&transcript).unwrap();
    let start = Instant::now();
    let jobs = vec![Job {
        ended: None,
        label: "a".into(),
        started: None,
        state: State::Running,
    }];
    let mut held = Held::default();
    for i in 0..=MAX_HELD {
        let at = start + Duration::from_millis(u64::try_from(i).unwrap());
        held.store(&format!("p{i}"), "t", &transcript, stamp, at, jobs.clone());
    }
    assert_eq!(held.len(), MAX_HELD);
    let found = |held: &Held, pane: &str| held.lookup(pane, "t", &transcript, stamp, start);
    assert!(found(&held, "p0").is_none());
    assert!(found(&held, "p1").is_some() && found(&held, &format!("p{MAX_HELD}")).is_some());
    // Storing a held pane again replaces it, evicting nothing.
    held.store("p1", "t", &transcript, stamp, start, Vec::new());
    assert_eq!(held.len(), MAX_HELD);
    assert_eq!(found(&held, "p1"), Some(Vec::new()));
    assert!(found(&held, "p2").is_some());
}
