//! Reading an agent's last reply to the phone: the transcript's shapes, the
//! limits on what is read and sent, the paths it may come from, and the
//! route's token, gate and statuses.
use crate::remote::{
    api::{Api, Backend, Failure, Image},
    config::Settings,
    devices::Store,
    http::{Method, Request},
    last_reply::{self, Error, LastReply, MAX_TEXT, Session},
    terminal::{Input, Screen},
};
use crate::{controls::Command, navigation::OwnedNavigationTarget};
use serde_json::{Value, json};
use std::{
    fs,
    net::{IpAddr, Ipv4Addr},
    path::Path,
    sync::{Arc, Mutex},
    time::Instant,
};

const SESSION: &str = "1b57a8cc-07d5-44f6-a964-35e5af9cd2da";

fn lines(values: &[Value]) -> Vec<u8> {
    let mut out = Vec::new();
    for value in values {
        out.extend_from_slice(value.to_string().as_bytes());
        out.push(b'\n');
    }
    out
}

fn prompt(text: &str) -> Value {
    json!({ "type": "user", "message": { "role": "user", "content": text } })
}

fn tool_result() -> Value {
    json!({ "type": "user", "message": { "role": "user",
        "content": [{ "type": "tool_result", "tool_use_id": "t1", "content": "ok" }] } })
}

fn assistant(blocks: &Value) -> Value {
    json!({ "type": "assistant", "uuid": "u-1", "timestamp": "2026-11-20T15:14:53.728Z",
        "isSidechain": false,
        "message": { "id": "msg_1", "model": "claude-opus-5-5", "content": blocks } })
}

fn said(text: &str) -> Value {
    assistant(&json!([{ "type": "text", "text": text }]))
}

fn text_of(bytes: &[u8]) -> Option<String> {
    last_reply::parse(bytes).map(|reply| reply.text)
}

#[test]
fn the_reply_is_the_last_text_after_the_last_prompt() {
    let transcript = lines(&[
        prompt("first"),
        said("old answer"),
        prompt("second"),
        assistant(&json!([{ "type": "thinking", "thinking": "hmm" }])),
        assistant(&json!([{ "type": "tool_use", "id": "t1", "name": "Bash", "input": {} }])),
        tool_result(),
        said("**Done.** Two files changed."),
    ]);
    let reply = last_reply::parse(&transcript).unwrap();
    assert_eq!(reply.text, "**Done.** Two files changed.");
    assert_eq!((reply.id.as_str(), reply.truncated), ("u-1", false));
    assert_eq!(reply.timestamp, "2026-11-20T15:14:53.728Z");
}

#[test]
fn thinking_and_tool_calls_never_reach_the_phone() {
    let transcript = lines(&[
        prompt("go"),
        assistant(&json!([
            { "type": "thinking", "thinking": "secret plan" },
            { "type": "text", "text": "Running it." },
            { "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "rm -rf x" } },
        ])),
    ]);
    assert_eq!(text_of(&transcript).as_deref(), Some("Running it."));
}

#[test]
fn a_turn_without_text_is_no_reply_rather_the_one_before() {
    let transcript = lines(&[
        prompt("one"),
        said("old answer"),
        prompt("two"),
        assistant(&json!([{ "type": "thinking", "thinking": "hmm" }])),
        assistant(&json!([{ "type": "tool_use", "id": "t1", "name": "Bash", "input": {} }])),
        tool_result(),
    ]);
    assert_eq!(text_of(&transcript), None);
}

#[test]
fn tool_results_and_injected_lines_are_not_prompts() {
    let mut meta = prompt("<system-reminder>");
    meta["isMeta"] = json!(true);
    let transcript = lines(&[prompt("go"), said("The answer."), tool_result(), meta]);
    assert_eq!(text_of(&transcript).as_deref(), Some("The answer."));
}

#[test]
fn a_finished_background_task_is_not_a_prompt() {
    let notice = prompt("<task-notification>\n<task-id>b1</task-id>\n</task-notification>");
    let transcript = lines(&[prompt("go"), said("All done."), notice]);
    assert_eq!(text_of(&transcript).as_deref(), Some("All done."));
}

#[test]
fn side_chains_and_api_errors_are_not_the_agents_words() {
    let mut side = said("a subagent talking");
    side["isSidechain"] = json!(true);
    let mut failed = said("API Error: 529");
    failed["isApiErrorMessage"] = json!(true);
    let mut synthetic = said("No response requested.");
    synthetic["message"]["model"] = json!("<synthetic>");
    let transcript = lines(&[prompt("go"), said("Real."), side, failed, synthetic]);
    assert_eq!(text_of(&transcript).as_deref(), Some("Real."));
}

#[test]
fn lines_that_are_not_json_or_not_known_are_skipped() {
    let mut transcript = lines(&[prompt("go"), said("Fine.")]);
    transcript.extend_from_slice(b"{not json\n\n[1,2]\n{\"type\":\"attachment\"}\n");
    transcript.extend_from_slice(&lines(&[json!({ "type": "assistant", "message": 7 })]));
    assert_eq!(text_of(&transcript).as_deref(), Some("Fine."));
}

#[test]
fn text_is_a_plain_string_or_blocks_and_control_characters_go() {
    let transcript = lines(&[
        prompt("go"),
        assistant(&json!("one\u{1b}]0;title\u{7}\ttwo\r\nthree\u{85}")),
    ]);
    assert_eq!(
        text_of(&transcript).as_deref(),
        Some("one]0;title two\nthree")
    );
}

#[test]
fn a_long_reply_is_cut_at_a_character_boundary() {
    let long = "ế".repeat(2_000);
    let transcript = lines(&[prompt("go"), said(&long)]);
    let reply = last_reply::parse(&transcript).unwrap();
    assert!(reply.truncated);
    assert!(reply.text.len() <= MAX_TEXT);
    assert_eq!(reply.text.len(), MAX_TEXT / 3 * 3);
    assert!(reply.text.chars().all(|c| c == 'ế'));
}

struct Home {
    dir: tempfile::TempDir,
}

impl Home {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join("projects/-work-app")).unwrap();
        Self { dir }
    }
    fn projects(&self) -> std::path::PathBuf {
        self.dir.path().join("projects")
    }
    fn roots(&self) -> Vec<std::path::PathBuf> {
        vec![self.projects()]
    }
    fn transcript(&self, bytes: &[u8]) -> std::path::PathBuf {
        let path = self.projects().join(format!("-work-app/{SESSION}.jsonl"));
        fs::write(&path, bytes).unwrap();
        path
    }
}

fn session() -> Session {
    Session::Id(SESSION.to_owned())
}

#[test]
fn a_session_id_finds_its_transcript_in_any_project() {
    let home = Home::new();
    home.transcript(&lines(&[prompt("go"), said("Hello")]));
    let reply = last_reply::read(&home.roots(), &session()).unwrap();
    assert_eq!(reply.text, "Hello");
}

#[test]
fn only_the_end_of_a_big_transcript_is_read_and_a_cut_line_is_skipped() {
    let home = Home::new();
    // The first line is longer than the tail and its cut falls inside a
    // multi-byte character, so reading it as text would fail.
    let mut bytes = lines(&[json!({ "type": "attachment", "pad": "ế".repeat(500_000) })]);
    bytes.extend_from_slice(&lines(&[prompt("go"), said("Còn lại.")]));
    home.transcript(&bytes);
    let reply = last_reply::read(&home.roots(), &session()).unwrap();
    assert_eq!(reply.text, "Còn lại.");
}

#[test]
fn a_reply_older_than_the_tail_is_no_reply() {
    let home = Home::new();
    let mut bytes = lines(&[prompt("go"), said("Too far back")]);
    bytes.extend_from_slice(&lines(&[tool_result_of(2_000_000)]));
    home.transcript(&bytes);
    assert!(matches!(
        last_reply::read(&home.roots(), &session()),
        Err(Error::NoReply)
    ));
}

fn tool_result_of(size: usize) -> Value {
    json!({ "type": "user", "message": { "role": "user", "content": [
        { "type": "tool_result", "tool_use_id": "t1", "content": "x".repeat(size) }] } })
}

#[test]
fn a_session_id_is_checked_before_it_joins_a_path() {
    let home = Home::new();
    fs::write(home.dir.path().join("secret.jsonl"), lines(&[said("leak")])).unwrap();
    for id in [
        "../secret",
        "a/b",
        "",
        "id with space",
        "é",
        &"a".repeat(65),
    ] {
        let found = last_reply::read(&home.roots(), &Session::Id(id.to_owned()));
        assert!(matches!(found, Err(Error::BadId)), "{id:?}");
    }
    assert!(matches!(
        last_reply::read(&home.roots(), &Session::Id("0000-none".to_owned())),
        Err(Error::NoTranscript)
    ));
}

#[cfg(unix)]
#[test]
fn a_symlink_out_of_the_projects_folder_is_refused() {
    let home = Home::new();
    let outside = home.dir.path().join("secret.jsonl");
    fs::write(&outside, lines(&[prompt("go"), said("leak")])).unwrap();
    std::os::unix::fs::symlink(
        &outside,
        home.projects().join(format!("-work-app/{SESSION}.jsonl")),
    )
    .unwrap();
    assert!(matches!(
        last_reply::read(&home.roots(), &session()),
        Err(Error::Outside)
    ));
    assert!(matches!(
        last_reply::read(&home.roots(), &Session::Path(outside)),
        Err(Error::Outside)
    ));
}

#[cfg(unix)]
#[test]
fn a_file_swapped_for_a_symlink_after_resolving_is_not_read() {
    let home = Home::new();
    let real = home.transcript(&lines(&[prompt("go"), said("Real")]));
    assert!(last_reply::tail(&real).is_ok());
    let link = home.projects().join("-work-app/swapped.jsonl");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert!(matches!(last_reply::tail(&link), Err(Error::Outside)));
}

#[cfg(unix)]
#[test]
fn a_symlinked_folder_that_stays_inside_is_fine() {
    let home = Home::new();
    let real = home.transcript(&lines(&[prompt("go"), said("Inside")]));
    let link = home.projects().join("link.jsonl");
    std::os::unix::fs::symlink(&real, &link).unwrap();
    assert_eq!(
        last_reply::read(&home.roots(), &Session::Path(link))
            .unwrap()
            .text,
        "Inside"
    );
}

#[test]
fn a_path_session_must_be_a_transcript_inside_the_folder() {
    let home = Home::new();
    let inside = home.transcript(&lines(&[prompt("go"), said("Hello")]));
    assert_eq!(
        last_reply::read(&home.roots(), &Session::Path(inside))
            .unwrap()
            .text,
        "Hello"
    );
    let dotted = home.projects().join("-work-app/../../secret.jsonl");
    fs::write(home.dir.path().join("secret.jsonl"), b"{}").unwrap();
    for path in [
        dotted,
        "/etc/passwd".into(),
        Path::new("relative.jsonl").to_owned(),
    ] {
        let found = last_reply::read(&home.roots(), &Session::Path(path));
        assert!(matches!(found, Err(Error::Outside | Error::NoTranscript)));
    }
    // A folder with a transcript's name is not one.
    fs::create_dir(home.projects().join("-work-app/dir.jsonl")).unwrap();
    let folder = home.projects().join("-work-app/dir.jsonl");
    assert!(matches!(
        last_reply::read(&home.roots(), &Session::Path(folder)),
        Err(Error::NoTranscript)
    ));
    let wrong = home.projects().join("-work-app/notes.txt");
    fs::write(&wrong, b"hi").unwrap();
    assert!(matches!(
        last_reply::read(&home.roots(), &Session::Path(wrong)),
        Err(Error::NoTranscript)
    ));
}

#[test]
fn a_profiles_session_folder_is_a_root_too() {
    let home = Home::new();
    let profile = home
        .dir
        .path()
        .join("home/.config/claude-cli-profiles/.sessions/work");
    fs::create_dir_all(profile.join("projects/-w")).unwrap();
    fs::write(
        profile.join(format!("projects/-w/{SESSION}.jsonl")),
        lines(&[prompt("go"), said("From a profile")]),
    )
    .unwrap();
    let roots = last_reply::allowed_roots(vec![home.projects()], &home.dir.path().join("home"));
    assert_eq!(roots.len(), 2);
    let reply = last_reply::read(&roots, &session()).unwrap();
    assert_eq!(reply.text, "From a profile");
    // Not a root of its own: the first alone does not find it.
    assert!(matches!(
        last_reply::read(&home.roots(), &session()),
        Err(Error::NoTranscript)
    ));
    // A path under either root is inside; one under neither is not.
    let outside = home.dir.path().join("x.jsonl");
    fs::write(&outside, b"{}").unwrap();
    assert!(matches!(
        last_reply::read(&roots, &Session::Path(outside)),
        Err(Error::Outside)
    ));
}

#[test]
fn a_missing_projects_folder_is_no_transcript() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        last_reply::read(&[dir.path().join("none")], &session()),
        Err(Error::NoTranscript)
    ));
}

#[test]
fn only_a_claude_session_names_a_transcript() {
    let pane = |session: Value| json!({ "agent": "claude", "agent_session": session });
    assert_eq!(
        last_reply::session_of(&pane(
            json!({ "agent": "claude", "kind": "id", "value": "abc" })
        ))
        .unwrap(),
        Session::Id("abc".into())
    );
    assert_eq!(
        last_reply::session_of(&pane(
            json!({ "agent": "claude", "kind": "path", "value": "/x/y.jsonl" })
        ))
        .unwrap(),
        Session::Path("/x/y.jsonl".into())
    );
    for other in [
        pane(json!({ "agent": "codex", "kind": "id", "value": "abc" })),
        pane(Value::Null),
        json!({ "agent": "claude" }),
    ] {
        assert!(matches!(
            last_reply::session_of(&other),
            Err(Error::NotClaude)
        ));
    }
    for odd in [
        json!({ "agent": "claude", "kind": "url", "value": "abc" }),
        json!({ "agent": "claude", "kind": "id" }),
    ] {
        assert!(matches!(
            last_reply::session_of(&pane(odd)),
            Err(Error::NoTranscript)
        ));
    }
}

#[test]
fn only_a_failed_read_is_more_than_nothing_to_say() {
    let read = Error::Read {
        path: "x".into(),
        source: std::io::Error::other("boom"),
    };
    assert!(!read.is_absent());
    assert!(std::error::Error::source(&read).is_some());
    for absent in [
        Error::BadId,
        Error::NotClaude,
        Error::NoReply,
        Error::NoTranscript,
        Error::Outside,
    ] {
        assert!(absent.is_absent());
    }
}

#[cfg(unix)]
#[test]
fn the_daemons_pane_names_the_agents_session() {
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::net::UnixListener,
        thread,
    };
    let dir = tempfile::tempdir().unwrap();
    let api = UnixListener::bind(dir.path().join("h.sock")).unwrap();
    let served = thread::spawn(move || {
        let (stream, _) = api.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&stream).read_line(&mut line).unwrap();
        let reply = json!({ "id": "ofa:remote", "result": { "pane": {
            "pane_id": "w1:p8", "agent": "claude",
            "agent_session": { "agent": "claude", "kind": "id", "source": "herdr:claude", "value": SESSION } } } });
        (&stream)
            .write_all(format!("{reply}\n").as_bytes())
            .unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    });
    let pane =
        crate::remote::pane_attach::pane_get(&dir.path().join("h-client.sock"), "w1:p8").unwrap();
    let asked = served.join().unwrap();
    assert_eq!(
        (&asked["method"], &asked["params"]["pane_id"]),
        (&json!("pane.get"), &json!("w1:p8"))
    );
    assert_eq!(last_reply::session_of(&pane).unwrap(), session());
}

#[test]
fn the_route_hands_the_pane_to_the_app_and_answers_what_it_finds() {
    let phone = phone(true);
    let (status, body) = phone.get("/api/agents/w1:p8/last-reply");
    assert_eq!(status, 200);
    assert_eq!(body["text"], "Hello **there**");
    assert_eq!(
        (&body["pane_id"], &body["id"], &body["truncated"]),
        (&json!("w1:p8"), &json!("u-1"), &json!(false))
    );
    assert_eq!(body["timestamp"], "2026-11-20T15:14:53.728Z");
    assert!(body["server_time_ms"].as_u64().unwrap() > 1_700_000_000_000);
    assert_eq!(phone.asked(), ["w1:p8"]);
}

#[test]
fn no_reply_is_a_404_and_a_refusal_is_a_409() {
    let phone = phone(true);
    phone.set(Ok(None));
    let (status, body) = phone.get("/api/agents/w1:p8/last-reply");
    assert_eq!((status, &body["error"]), (404, &json!("no_reply")));
    phone.set(Err(Failure::Refused(
        "Only an agent on this computer".into(),
    )));
    assert_eq!(phone.get("/api/agents/w1:p8/last-reply").0, 409);
    phone.set(Err(Failure::Unavailable));
    assert_eq!(phone.get("/api/agents/w1:p8/last-reply").0, 504);
}

#[test]
fn a_conversation_is_as_private_as_the_terminal() {
    let off = phone(false);
    let (status, body) = off.get("/api/agents/w1:p8/last-reply");
    assert_eq!((status, &body["error"]), (403, &json!("terminal_disabled")));
    assert!(off.asked().is_empty());

    let on = phone(true);
    let unpaired = request(Method::Get, None, "/api/agents/w1:p8/last-reply");
    assert_eq!(on.send(unpaired).0, 401);
    assert_eq!(
        on.send(request(
            Method::Post,
            Some(&on.token),
            "/api/agents/w1:p8/last-reply"
        ))
        .0,
        405
    );
    assert!(on.asked().is_empty());
}

#[test]
fn a_pane_id_is_bounded_before_the_app_hears_it() {
    let phone = phone(true);
    for path in [
        "/api/agents//last-reply".to_owned(),
        "/api/agents/a;b/last-reply".to_owned(),
        "/api/agents/..:/last-reply/x".to_owned(),
        format!("/api/agents/{}/last-reply", "p".repeat(200)),
    ] {
        let (status, _) = phone.get(&path);
        assert!(matches!(status, 400 | 404), "{path}: {status}");
    }
    assert!(phone.asked().is_empty());
}

struct Replies {
    answer: Mutex<Result<Option<LastReply>, Failure>>,
    asked: Mutex<Vec<String>>,
}

fn hello() -> LastReply {
    LastReply {
        id: "u-1".into(),
        text: "Hello **there**".into(),
        timestamp: "2026-11-20T15:14:53.728Z".into(),
        truncated: false,
    }
}

impl Backend for Replies {
    fn last_reply(&self, pane_id: &str) -> Result<Option<LastReply>, Failure> {
        self.asked.lock().unwrap().push(pane_id.to_owned());
        match &*self.answer.lock().unwrap() {
            Ok(reply) => Ok(reply.as_ref().map(|reply| LastReply {
                id: reply.id.clone(),
                text: reply.text.clone(),
                timestamp: reply.timestamp.clone(),
                truncated: reply.truncated,
            })),
            Err(Failure::Busy) => Err(Failure::Busy),
            Err(Failure::Unavailable) => Err(Failure::Unavailable),
            Err(Failure::Refused(text)) => Err(Failure::Refused(text.clone())),
        }
    }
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
    fn send_image(&self, _: Image) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn paste_file(&self, _: std::path::PathBuf, _: Option<String>) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn switch_profile(&self, _: &str) -> Result<Value, Failure> {
        Ok(json!({}))
    }
}

struct Phone {
    api: Api,
    backend: Arc<Replies>,
    now: Instant,
    token: String,
    _dir: tempfile::TempDir,
}

fn phone(allow_terminal: bool) -> Phone {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let backend = Arc::new(Replies {
        answer: Mutex::new(Ok(Some(hello()))),
        asked: Mutex::default(),
    });
    let settings = Settings {
        allow_terminal,
        bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
        enabled: true,
        ..Settings::default()
    };
    let api = Api::new(settings, store.clone(), backend.clone());
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let pairing = json!({ "code": code.digits, "name": "Phone" });
    let mut pair = request(Method::Post, None, "/api/pair");
    pair.body = pairing.to_string().into_bytes();
    let paired = api.handle(&pair, now, 1_700_000_000);
    let paired: Value = serde_json::from_slice(&paired.body).unwrap();
    Phone {
        api,
        backend,
        now,
        token: paired["token"].as_str().unwrap().to_owned(),
        _dir: dir,
    }
}

fn request(method: Method, token: Option<&str>, path: &str) -> Request {
    let mut headers = vec![("host".to_owned(), "127.0.0.1:7878".to_owned())];
    if let Some(token) = token {
        headers.push(("authorization".to_owned(), format!("Bearer {token}")));
    }
    if method == Method::Post {
        headers.push(("content-type".to_owned(), "application/json".to_owned()));
        headers.push(("x-ofa-remote".to_owned(), "1".to_owned()));
    }
    Request {
        body: Vec::new(),
        headers,
        method,
        path: path.to_owned(),
        peer: None,
    }
}

impl Phone {
    fn get(&self, path: &str) -> (u16, Value) {
        self.send(request(Method::Get, Some(&self.token), path))
    }

    fn send(&self, request: Request) -> (u16, Value) {
        let response = self.api.handle(&request, self.now, 1_700_000_000);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    fn set(&self, answer: Result<Option<LastReply>, Failure>) {
        *self.backend.answer.lock().unwrap() = answer;
    }

    fn asked(&self) -> Vec<String> {
        self.backend.asked.lock().unwrap().clone()
    }
}
