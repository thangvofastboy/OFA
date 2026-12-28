//! The phone's claude-swap, /mods and /tutien commands: the catalog, the
//! preview that hands out a single-use token, and the send that types the
//! previewed text, then Enter, into the Claude pane it names.
use super::terminal::{KEY, LAN, keyed, with_key};
use crate::claude_commands::{Danger, Refusal};
use crate::remote::{
    api::{Api, Backend, ClaudeAnswer, ClaudeCall, ClaudeFailure, ClaudePane, Failure, Typed},
    config::Settings,
    devices::Store,
    http::{Method, Request},
    terminal::{Input, Screen},
};
use crate::{controls::Command, navigation::OwnedNavigationTarget};
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

const HOST: &str = "127.0.0.1:7878";
/// A pane the stub says runs another agent.
const CODEX: &str = "p-codex";

/// Run inside the window's Words step, as the words are being typed.
type DuringWords = Box<dyn Fn() + Send>;

#[derive(Default)]
struct Claude {
    calls: Mutex<Vec<ClaudeCall>>,
    during_words: Mutex<Option<DuringWords>>,
    enter_fails: Mutex<bool>,
    /// Told when the terminal's ordinary input reaches the pane.
    input_seen: Mutex<Option<mpsc::SyncSender<()>>>,
    /// Words, Enter and ordinary input, in the order they reached the pane.
    order: Mutex<Vec<&'static str>>,
    /// How the window's Words step fails, if it does.
    words_fail: Mutex<Option<fn() -> ClaudeFailure>>,
}

impl Claude {
    fn calls(&self) -> Vec<ClaudeCall> {
        self.calls.lock().unwrap().clone()
    }

    fn typed(&self) -> Vec<ClaudeCall> {
        self.calls()
            .into_iter()
            .filter(|call| !matches!(call, ClaudeCall::Pane { .. }))
            .collect()
    }
}

impl Backend for Claude {
    fn claude(&self, call: ClaudeCall) -> Result<ClaudeAnswer, ClaudeFailure> {
        self.calls.lock().unwrap().push(call.clone());
        match call {
            ClaudeCall::Words { .. } => self.order.lock().unwrap().push("words"),
            ClaudeCall::Enter { .. } => self.order.lock().unwrap().push("enter"),
            ClaudeCall::Pane { .. } => {}
        }
        if let (ClaudeCall::Words { .. }, Some(during)) =
            (&call, &*self.during_words.lock().unwrap())
        {
            during();
        }
        match call {
            ClaudeCall::Pane { pane, .. } if pane == CODEX => Err(Refusal::NotClaude.into()),
            ClaudeCall::Pane { host, .. } => {
                let host_id = host.unwrap_or_else(|| "this".to_owned());
                Ok(ClaudeAnswer::Pane(ClaudePane {
                    boot_id: "boot-1".to_owned(),
                    host: format!("Host {host_id}"),
                    host_id,
                    tab: "tab 1".to_owned(),
                    tab_id: "t0".to_owned(),
                }))
            }
            ClaudeCall::Words { host, .. } => match *self.words_fail.lock().unwrap() {
                Some(failure) => Err(failure()),
                None => Ok(ClaudeAnswer::Typed(Typed {
                    boot_id: "boot-1".to_owned(),
                    host_id: host,
                })),
            },
            ClaudeCall::Enter { .. } if *self.enter_fails.lock().unwrap() => {
                Err(Refusal::AgentBlocked.into())
            }
            ClaudeCall::Enter { .. } => Ok(ClaudeAnswer::Entered),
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
        self.order.lock().unwrap().push("input");
        if let Some(seen) = &*self.input_seen.lock().unwrap() {
            let _ = seen.try_send(());
        }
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
    fn paste_file(&self, _: std::path::PathBuf, _: Option<String>) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn switch_profile(&self, _: &str) -> Result<Value, Failure> {
        Ok(json!({}))
    }
}

struct Phone {
    api: Api,
    claude: Arc<Claude>,
    key: Option<&'static str>,
    now: Instant,
    token: String,
    _dir: tempfile::TempDir,
}

fn local() -> Settings {
    Settings {
        allow_terminal: true,
        bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
        enabled: true,
        ..Settings::default()
    }
}

fn phone() -> Phone {
    phone_with(local())
}

fn phone_with(settings: Settings) -> Phone {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let claude = Arc::new(Claude::default());
    let api = Api::new(settings, store.clone(), claude.clone());
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let pair = json!({ "code": code.digits, "name": "Phone" });
    let paired = api.handle(
        &request(Method::Post, "/api/pair", None, Some(&pair)),
        now,
        0,
    );
    let paired: Value = serde_json::from_slice(&paired.body).unwrap();
    Phone {
        api,
        claude,
        key: None,
        now,
        token: paired["token"].as_str().unwrap().to_owned(),
        _dir: dir,
    }
}

fn request(method: Method, path: &str, token: Option<&str>, body: Option<&Value>) -> Request {
    let mut headers = vec![
        ("host".to_owned(), HOST.to_owned()),
        ("content-type".to_owned(), "application/json".to_owned()),
        ("x-ofa-remote".to_owned(), "1".to_owned()),
    ];
    if let Some(token) = token {
        headers.push(("authorization".to_owned(), format!("Bearer {token}")));
    }
    Request {
        body: body
            .map(|body| body.to_string().into_bytes())
            .unwrap_or_default(),
        headers,
        method,
        path: path.to_owned(),
        listener: crate::remote::http::Listener::Main,
        peer: None,
    }
}

impl Phone {
    fn call(&self, mut request: Request, after: Duration) -> (u16, Value) {
        if let Some(key) = self.key {
            request = with_key(request, key);
        }
        let response = self.api.handle(&request, self.now + after, 0);
        let answer = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, answer)
    }

    fn catalog(&self, lang: Option<&str>) -> (u16, Value) {
        let mut get = request(Method::Get, "/api/claude/commands", Some(&self.token), None);
        if let Some(lang) = lang {
            get.headers.push(("x-ofa-lang".to_owned(), lang.to_owned()));
        }
        self.call(get, Duration::ZERO)
    }

    fn preview(&self, body: &Value) -> (u16, Value) {
        let post = request(
            Method::Post,
            "/api/claude/commands/preview",
            Some(&self.token),
            Some(body),
        );
        self.call(post, Duration::ZERO)
    }

    fn send_at(&self, body: &Value, after: Duration) -> (u16, Value) {
        let post = request(
            Method::Post,
            "/api/claude/commands/send",
            Some(&self.token),
            Some(body),
        );
        self.call(post, after)
    }

    fn send(&self, body: &Value) -> (u16, Value) {
        self.send_at(body, Duration::ZERO)
    }

    /// The token of a preview that must succeed.
    fn token_for(&self, body: &Value) -> String {
        let (status, answer) = self.preview(body);
        assert_eq!(status, 200, "{answer}");
        answer["token"].as_str().unwrap().to_owned()
    }
}

fn rows(catalog: &Value) -> Vec<&Value> {
    catalog["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| group["rows"].as_array().unwrap())
        .collect()
}

fn row<'a>(catalog: &'a Value, id: &str) -> Option<&'a Value> {
    rows(catalog).into_iter().find(|row| row["id"] == id)
}

/// A value each slot accepts, read from the catalog the phone was sent.
fn sample(slot: &Value) -> Value {
    match slot["kind"].as_str().unwrap() {
        "choice" => slot["options"][0].clone(),
        "custom" => json!("list"),
        "number" => json!(slot["min"].as_u64().unwrap().to_string()),
        "prose" => json!("a sample line"),
        _ => json!("sample"),
    }
}

#[test]
fn the_catalog_leaves_out_what_only_runs_at_the_computer() {
    let phone = phone();
    let (status, catalog) = phone.catalog(None);
    assert_eq!(status, 200);
    assert!(catalog["version"].as_str().is_some_and(|v| !v.is_empty()));
    assert!(row(&catalog, "profile.swap").is_some());
    assert!(row(&catalog, "profile.custom").is_some());
    for hidden in [
        "mods.changelog",
        "mods.changelog_write",
        "mods.copy",
        "mods.sel",
        "mods.standup",
        "mods.web",
        "profile.completion",
        "profile.folder",
        "profile.web",
        "tutien.web",
    ] {
        assert!(row(&catalog, hidden).is_none(), "{hidden}");
    }
    let swap = row(&catalog, "profile.swap").unwrap();
    assert_eq!(swap["label"], "Switch to a profile");
    assert_eq!(swap["template"], "/profile swap {name}");
    assert_eq!(swap["slots"][0]["kind"], "profile_name");
    assert_eq!(swap["idle_only"], true);
    assert_eq!(
        row(&catalog, "profile.delete").unwrap()["danger"],
        "destructive"
    );
    assert_eq!(
        row(&catalog, "profile.custom").unwrap()["danger"],
        "destructive"
    );
    assert_eq!(row(&catalog, "tutien.buy").unwrap()["danger"], "confirm");
    assert_eq!(row(&catalog, "profile.list").unwrap()["danger"], "none");
    // A rule is kept in the system prompt; the bare board keeps nothing.
    assert_eq!(row(&catalog, "mods.rule_add").unwrap()["danger"], "confirm");
    assert_eq!(row(&catalog, "mods.todo").unwrap()["danger"], "none");
}

#[test]
fn the_catalog_speaks_vietnamese_when_asked() {
    let phone = phone();
    let (_, catalog) = phone.catalog(Some("vi"));
    let swap = row(&catalog, "profile.swap").unwrap();
    assert_eq!(swap["label"], "Đổi sang một profile");
    assert_eq!(swap["section"], "Đổi tài khoản");
    let (_, english) = phone.catalog(Some("en"));
    assert_eq!(
        row(&english, "profile.swap").unwrap()["label"],
        "Switch to a profile"
    );
}

#[test]
fn every_listed_row_previews() {
    let phone = phone();
    let (_, catalog) = phone.catalog(None);
    for row in rows(&catalog) {
        let slots: Vec<Value> = row["slots"]
            .as_array()
            .unwrap()
            .iter()
            .map(sample)
            .collect();
        let body = json!({ "id": row["id"], "slots": slots, "pane_id": "p0", "host_id": "h1" });
        let (status, answer) = phone.preview(&body);
        assert_eq!(status, 200, "{}: {answer}", row["id"]);
        assert_eq!(answer["danger"], row["danger"], "{}", row["id"]);
    }
}

#[test]
fn a_preview_names_the_text_host_and_tab() {
    let phone = phone();
    let body = json!({ "id": "profile.swap", "slots": ["work"], "pane_id": "p0", "host_id": "h2" });
    let (status, answer) = phone.preview(&body);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["text"], "/profile swap work");
    assert_eq!(answer["danger"], "none");
    assert_eq!(answer["host"], "Host h2");
    assert_eq!(answer["host_id"], "h2");
    assert_eq!(answer["tab"], "tab 1");
    assert_eq!(answer["idle_only"], true);
    assert_eq!(answer["token"].as_str().unwrap().len(), 32);
    assert_eq!(
        phone.claude.calls(),
        vec![ClaudeCall::Pane {
            danger: Danger::None,
            host: Some("h2".to_owned()),
            idle_only: true,
            pane: "p0".to_owned(),
        }]
    );
    // A preview types nothing, so it is not input.
    assert_eq!(phone.api.last_input(), None);
}

#[test]
fn send_types_the_previewed_words_then_enter_once() {
    let phone = phone();
    let token = phone.token_for(&json!({ "id": "profile.list", "slots": [], "pane_id": "p0" }));
    let (status, answer) = phone.send(&json!({ "token": token }));
    assert_eq!(status, 200, "{answer}");
    // Without host_id the preview's host is kept, so Enter follows the words.
    assert_eq!(
        phone.claude.typed(),
        vec![
            ClaudeCall::Words {
                boot_id: "boot-1".to_owned(),
                host: "this".to_owned(),
                idle_only: false,
                pane: "p0".to_owned(),
                tab_id: "t0".to_owned(),
                text: "/profile list".to_owned(),
            },
            ClaudeCall::Enter {
                idle_only: false,
                pane: "p0".to_owned(),
                typed: Typed {
                    boot_id: "boot-1".to_owned(),
                    host_id: "this".to_owned(),
                },
            },
        ]
    );
    assert_eq!(phone.api.last_input(), Some(phone.now));
    // A double tap or a resent request cannot type it twice.
    let (status, answer) = phone.send(&json!({ "token": token }));
    assert_eq!((status, &answer["error"]), (404, &json!("unknown_token")));
    assert_eq!(phone.claude.typed().len(), 2);
}

#[test]
fn a_token_must_match_a_preview_and_expires_after_a_minute() {
    let phone = phone();
    let (status, answer) = phone.send(&json!({ "token": "0".repeat(32) }));
    assert_eq!((status, &answer["error"]), (404, &json!("unknown_token")));
    let preview = json!({ "id": "profile.list", "slots": [], "pane_id": "p0" });
    let token = phone.token_for(&preview);
    let (status, _) = phone.send_at(&json!({ "token": token }), Duration::from_secs(61));
    assert_eq!(status, 404);
    let token = phone.token_for(&preview);
    let (status, _) = phone.send_at(&json!({ "token": token }), Duration::from_secs(59));
    assert_eq!(status, 200);
    for body in [
        json!({}),
        json!({ "token": 5 }),
        json!({ "token": "x".repeat(200) }),
    ] {
        assert_eq!(phone.send(&body).0, 400, "{body}");
    }
}

#[test]
fn the_table_keeps_only_the_newest_previews() {
    let phone = phone();
    let preview = json!({ "id": "profile.list", "slots": [], "pane_id": "p0" });
    let oldest = phone.token_for(&preview);
    for _ in 0..32 {
        phone.token_for(&preview);
    }
    assert_eq!(phone.send(&json!({ "token": oldest })).0, 404);
}

#[test]
fn a_destructive_command_needs_confirmed_and_a_host() {
    let phone = phone();
    let delete = json!({ "id": "profile.delete", "slots": ["work"], "pane_id": "p0" });
    let (status, answer) = phone.preview(&delete);
    assert_eq!((status, &answer["error"]), (400, &json!("host_required")));
    let buy = json!({ "id": "tutien.buy", "slots": ["kiem"], "pane_id": "p0" });
    assert_eq!(phone.preview(&buy).0, 400);
    let custom = json!({ "id": "profile.custom", "slots": ["list"], "pane_id": "p0" });
    assert_eq!(phone.preview(&custom).0, 400);
    assert!(phone.claude.calls().is_empty());

    let delete =
        json!({ "id": "profile.delete", "slots": ["work"], "pane_id": "p0", "host_id": "h1" });
    let (_, answer) = phone.preview(&delete);
    assert_eq!(answer["danger"], "destructive");
    assert_eq!(answer["text"], "/profile delete work");
    let token = answer["token"].as_str().unwrap().to_owned();
    let (status, answer) = phone.send(&json!({ "token": token, "confirmed": false }));
    assert_eq!(
        (status, &answer["error"]),
        (400, &json!("confirm_required"))
    );
    assert!(phone.claude.typed().is_empty());
    let token = phone.token_for(&delete);
    let (status, answer) = phone.send(&json!({ "token": token, "confirmed": true }));
    assert_eq!(status, 200, "{answer}");
    let pane = &phone.claude.calls()[..];
    assert!(pane.contains(&ClaudeCall::Pane {
        danger: Danger::Destructive,
        host: Some("h1".to_owned()),
        idle_only: false,
        pane: "p0".to_owned(),
    }));
}

#[test]
fn host_desktop_commands_are_refused_however_they_are_named() {
    let phone = phone();
    for (id, slots) in [
        ("profile.web", json!([])),
        ("mods.standup", json!([])),
        ("profile.custom", json!(["dashboard"])),
        ("profile.custom", json!(["web --port 9000"])),
        ("mods.custom", json!(["copy 2"])),
        ("tutien.custom", json!(["web"])),
    ] {
        let body = json!({ "id": id, "slots": slots, "pane_id": "p0", "host_id": "h1" });
        let (status, answer) = phone.preview(&body);
        assert_eq!(
            (status, &answer["error"]),
            (403, &json!("host_desktop")),
            "{id} {slots}"
        );
    }
    assert!(phone.claude.calls().is_empty());
}

#[test]
fn a_bad_or_secret_command_is_refused_before_the_app_is_asked() {
    let phone = phone();
    let body = |id: &str, slots: Value| json!({ "id": id, "slots": slots, "pane_id": "p0", "host_id": "h1" });
    let (status, answer) = phone.preview(&body("profile.custom", json!(["api-key p k"])));
    assert_eq!((status, &answer["error"]), (403, &json!("excluded")));
    let (status, answer) = phone.preview(&body("profile.swap", json!(["delete x"])));
    assert_eq!((status, &answer["error"]), (400, &json!("bad_command")));
    let (status, answer) = phone.preview(&body("profile.nope", json!([])));
    assert_eq!((status, &answer["error"]), (404, &json!("unknown_command")));
    for bad in [
        json!({ "id": "profile.list", "slots": [] }),
        json!({ "id": "profile.list", "slots": [], "pane_id": "p0", "host_id": 7 }),
        json!({ "id": "profile.list", "pane_id": "p0" }),
        json!({ "id": "profile.list", "slots": [1], "pane_id": "p0" }),
        json!({ "id": "profile.list", "slots": vec!["a"; 9], "pane_id": "p0" }),
        json!({ "id": "profile.swap", "slots": ["a".repeat(2_000)], "pane_id": "p0" }),
        json!({ "id": "x".repeat(200), "slots": [], "pane_id": "p0" }),
    ] {
        assert_eq!(phone.preview(&bad).0, 400, "{bad}");
    }
    assert!(phone.claude.calls().is_empty());
}

#[test]
fn prose_is_bounded_in_characters_not_bytes() {
    let phone = phone();
    let note = |text: String| json!({ "id": "mods.find", "slots": [text], "pane_id": "p0" });
    let (status, answer) = phone.preview(&note("ề".repeat(200)));
    assert_eq!(status, 200, "{answer}");
    let (status, answer) = phone.preview(&note("ề".repeat(201)));
    assert_eq!((status, &answer["error"]), (400, &json!("bad_command")));
}

#[test]
fn a_pane_without_claude_is_refused() {
    let phone = phone();
    let body = json!({ "id": "profile.list", "slots": [], "pane_id": CODEX });
    let (status, answer) = phone.preview(&body);
    assert_eq!((status, &answer["error"]), (409, &json!("not_claude")));
}

#[test]
fn a_failed_recheck_before_enter_is_partly_typed() {
    let phone = phone();
    let token = phone.token_for(&json!({ "id": "profile.list", "slots": [], "pane_id": "p0" }));
    *phone.claude.enter_fails.lock().unwrap() = true;
    let (status, answer) = phone.send(&json!({ "token": token }));
    assert_eq!((status, &answer["error"]), (500, &json!("partly_typed")));
    assert!(answer["message"].as_str().unwrap().contains("prompt"));
    assert!(matches!(
        phone.claude.typed()[..],
        [ClaudeCall::Words { .. }, ClaudeCall::Enter { .. }]
    ));
}

#[test]
fn the_terminal_gate_guards_every_route() {
    let disabled = phone_with(Settings {
        allow_terminal: false,
        ..local()
    });
    let mut keyless = phone_with(keyed(LAN));
    let preview = json!({ "id": "profile.list", "slots": [], "pane_id": "p0" });
    let send = json!({ "token": "0".repeat(32) });
    for (phone, code) in [
        (&disabled, "terminal_disabled"),
        (&keyless, "terminal_secret"),
    ] {
        for (status, answer) in [
            phone.catalog(None),
            phone.preview(&preview),
            phone.send(&send),
        ] {
            assert_eq!((status, &answer["error"]), (403, &json!(code)));
        }
        assert!(phone.claude.calls().is_empty());
    }
    keyless.key = Some(KEY);
    assert_eq!(keyless.preview(&preview).0, 200);
}

#[test]
fn wrong_secret_keys_lock_the_commands_out() {
    let mut phone = phone_with(keyed(LAN));
    phone.key = Some("guess-guess-guess-1");
    let preview = json!({ "id": "profile.list", "slots": [], "pane_id": "p0" });
    for _ in 0..10 {
        phone.preview(&preview);
    }
    phone.key = Some(KEY);
    assert_eq!(phone.preview(&preview).0, 429);
}

#[test]
fn each_route_takes_one_method() {
    let phone = phone();
    let get = |path: &str| request(Method::Get, path, Some(&phone.token), None);
    let post = |path: &str| request(Method::Post, path, Some(&phone.token), Some(&json!({})));
    assert_eq!(
        phone.call(post("/api/claude/commands"), Duration::ZERO).0,
        405
    );
    assert_eq!(
        phone
            .call(get("/api/claude/commands/preview"), Duration::ZERO)
            .0,
        405
    );
    assert_eq!(
        phone
            .call(get("/api/claude/commands/send"), Duration::ZERO)
            .0,
        405
    );
}

#[test]
fn an_app_without_the_call_is_unavailable() {
    let failure: ClaudeFailure = Failure::Unavailable.into();
    assert!(
        matches!(failure, ClaudeFailure::App(Failure::Unavailable)),
        "{failure:?}"
    );
}

#[test]
fn a_preview_from_before_a_restart_types_nothing() {
    let phone = phone();
    let token = phone.token_for(&json!({ "id": "profile.list", "slots": [], "pane_id": "p0" }));
    *phone.claude.words_fail.lock().unwrap() = Some(|| ClaudeFailure::Stale);
    let (status, answer) = phone.send(&json!({ "token": token }));
    assert_eq!((status, &answer["error"]), (409, &json!("stale_preview")));
    let Some(ClaudeCall::Words {
        boot_id, tab_id, ..
    }) = phone.claude.typed().pop()
    else {
        panic!("{:?}", phone.claude.calls());
    };
    // The send carries what the preview saw, for the window to compare.
    assert_eq!((boot_id.as_str(), tab_id.as_str()), ("boot-1", "t0"));
    assert_eq!(phone.api.last_input(), None);
}

#[test]
fn two_sends_to_one_pane_never_interleave() {
    let phone = phone();
    let first = phone.token_for(&json!({ "id": "profile.list", "slots": [], "pane_id": "p0" }));
    let second =
        phone.token_for(&json!({ "id": "profile.swap", "slots": ["work"], "pane_id": "p0" }));
    let start = std::sync::Barrier::new(2);
    std::thread::scope(|scope| {
        for token in [&first, &second] {
            let (phone, start) = (&phone, &start);
            scope.spawn(move || {
                start.wait();
                assert_eq!(phone.send(&json!({ "token": token })).0, 200);
            });
        }
    });
    // Each send's Enter follows its own words, never the other's.
    let steps: Vec<&str> = phone
        .claude
        .typed()
        .iter()
        .map(|call| match call {
            ClaudeCall::Words { .. } => "words",
            ClaudeCall::Enter { .. } => "enter",
            ClaudeCall::Pane { .. } => "pane",
        })
        .collect();
    assert_eq!(steps, ["words", "enter", "words", "enter"]);
}

#[test]
fn a_connection_that_drops_the_words_is_refused_with_its_cause_kept() {
    fn dropped() -> ClaudeFailure {
        ClaudeFailure::Send(herdr_client::Error::Io(std::io::Error::other(
            "socket closed",
        )))
    }
    // The cause travels as a source until the reply is made.
    let failure = dropped();
    assert!(std::error::Error::source(&failure).is_some(), "{failure:?}");
    let phone = phone();
    let token = phone.token_for(&json!({ "id": "profile.list", "slots": [], "pane_id": "p0" }));
    *phone.claude.words_fail.lock().unwrap() = Some(dropped);
    let (status, answer) = phone.send(&json!({ "token": token }));
    assert_eq!(
        (status, &answer["error"]),
        (409, &json!("refused")),
        "{answer}"
    );
    assert!(
        !phone
            .claude
            .typed()
            .iter()
            .any(|call| matches!(call, ClaudeCall::Enter { .. })),
        "no Enter after words that never arrived"
    );
    assert_eq!(phone.api.last_input(), None);
}

#[test]
fn a_words_step_the_app_gave_up_on_may_still_type() {
    let phone = phone();
    let token = phone.token_for(&json!({ "id": "profile.list", "slots": [], "pane_id": "p0" }));
    *phone.claude.words_fail.lock().unwrap() = Some(|| ClaudeFailure::App(Failure::Unavailable));
    let (status, answer) = phone.send(&json!({ "token": token }));
    assert_eq!(
        (status, &answer["error"]),
        (500, &json!("partly_typed")),
        "{answer}"
    );
    assert_eq!(*phone.claude.order.lock().unwrap(), ["words"]);
    // Busy was never queued, so nothing can arrive later.
    let token = phone.token_for(&json!({ "id": "profile.list", "slots": [], "pane_id": "p0" }));
    *phone.claude.words_fail.lock().unwrap() = Some(|| ClaudeFailure::App(Failure::Busy));
    let (status, answer) = phone.send(&json!({ "token": token }));
    assert_eq!(
        (status, &answer["error"]),
        (503, &json!("busy")),
        "{answer}"
    );
}

#[test]
fn terminal_input_waits_for_a_claude_send_in_progress() {
    let phone = phone();
    let token = phone.token_for(&json!({ "id": "profile.list", "slots": [], "pane_id": "p0" }));
    let (started, words_started) = mpsc::sync_channel(1);
    let (seen, input_seen) = mpsc::sync_channel(1);
    *phone.claude.input_seen.lock().unwrap() = Some(seen);
    // The words step gives the input a bounded while to slip in; it only
    // can if the input does not wait for the send's Enter.
    *phone.claude.during_words.lock().unwrap() = Some(Box::new(move || {
        started.send(()).unwrap();
        let _ = input_seen.recv_timeout(Duration::from_millis(300));
    }));
    std::thread::scope(|scope| {
        let send = scope.spawn(|| phone.send(&json!({ "token": token })).0);
        words_started.recv().unwrap();
        let input = json!({ "text": "hi", "pane_id": "p0" });
        let post = request(
            Method::Post,
            "/api/terminal/input",
            Some(&phone.token),
            Some(&input),
        );
        assert_eq!(phone.call(post, Duration::ZERO).0, 200);
        assert_eq!(send.join().unwrap(), 200);
    });
    assert_eq!(
        *phone.claude.order.lock().unwrap(),
        ["words", "enter", "input"]
    );
}
