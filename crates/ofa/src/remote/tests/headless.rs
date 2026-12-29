//! Before its user logs in, a headless OFA answers only the routes marked for
//! before login, runs only the `/api/command` commands that act on Herdr, and
//! pairs only with a code issued over SSH. The login state comes from logind's
//! files alone.
use super::api::{HOST, Stub, request};
use super::notices::TEST_LOCK;
use crate::remote::{
    api::{
        Api,
        route_spec::{PreLogin, RouteSpec, is_param},
        router::TABLES,
    },
    config::Settings,
    desk,
    devices::Store,
    headless::{Login, LoginState, read, state_of},
    http::{Listener, Method},
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, PoisonError},
    time::Instant,
};

const UID: u32 = 1000;

fn session(kind: &str, active: &str, uid: u32) -> String {
    format!(
        "# This is private data. Do not parse.\nUID={uid}\nUSER=me\nACTIVE={active}\nTYPE={kind}\nCLASS=user\n"
    )
}

#[test]
fn only_an_active_graphical_session_of_this_user_is_a_login() {
    let user = "NAME=me\nSTATE=active\nDISPLAY=3\nSESSIONS=3 c1\n";
    let of = |text: String| move |id: &str| (id == "3").then(|| text.clone());
    assert_eq!(
        state_of(Some(user), UID, of(session("wayland", "1", UID))),
        LoginState::LoggedIn
    );
    assert_eq!(
        state_of(Some(user), UID, of(session("x11", "1", UID))),
        LoginState::LoggedIn
    );
    for waiting in [
        session("wayland", "0", UID),
        session("tty", "1", UID),
        session("wayland", "1", 1001),
        String::new(),
    ] {
        assert_eq!(
            state_of(Some(user), UID, of(waiting)),
            LoginState::WaitingForLogin
        );
    }
    assert_eq!(
        state_of(None, UID, |_| panic!("no user file")),
        LoginState::WaitingForLogin
    );
    let no_display = "NAME=me\nSTATE=lingering\nSESSIONS=\n";
    assert_eq!(
        state_of(Some(no_display), UID, |_| panic!("no display")),
        LoginState::WaitingForLogin
    );
    for odd in ["DISPLAY=../../etc/passwd\n", "DISPLAY=\n", "DISPLAY=3 4\n"] {
        assert_eq!(
            state_of(Some(odd), UID, |_| panic!("not a session id")),
            LoginState::WaitingForLogin
        );
    }
}

#[test]
fn read_follows_logind_files_and_a_missing_one_waits() {
    let dir = tempfile::tempdir().unwrap();
    let run = dir.path();
    assert_eq!(read(run, UID), LoginState::WaitingForLogin);
    std::fs::create_dir_all(run.join("users")).unwrap();
    std::fs::create_dir_all(run.join("sessions")).unwrap();
    std::fs::write(run.join("users").join(UID.to_string()), "DISPLAY=c2\n").unwrap();
    assert_eq!(read(run, UID), LoginState::WaitingForLogin);
    std::fs::write(run.join("sessions/c2"), session("wayland", "1", UID)).unwrap();
    assert_eq!(read(run, UID), LoginState::LoggedIn);
}

struct Phone {
    api: Api,
    login: Login,
    now: Instant,
    stub: Arc<Stub>,
    store: Arc<Store>,
    token: String,
    _dir: tempfile::TempDir,
}

impl Phone {
    /// A phone paired while the user was logged in.
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(Some(dir.path().to_owned())));
        let stub = Arc::new(Stub::default());
        let settings = Settings {
            allow_terminal: true,
            ..Settings::default()
        };
        let login = Login::fixed(LoginState::LoggedIn);
        let api = Api::new(settings, store.clone(), stub.clone()).waiting_on(Some(login.clone()));
        let now = Instant::now();
        let code = store.begin_pairing(now).unwrap();
        let body = json!({ "code": code.digits, "name": "Phone" }).to_string();
        let paired = api.handle(
            &request(Method::Post, "/api/pair", HOST, None, Some(&body)),
            now,
            1_700_000_000,
        );
        let paired: Value = serde_json::from_slice(&paired.body).unwrap();
        Self {
            api,
            login,
            now,
            stub,
            store,
            token: paired["token"].as_str().unwrap().to_owned(),
            _dir: dir,
        }
    }

    fn send(&self, method: Method, path: &str, body: Option<&str>) -> (u16, Value) {
        let body = body.or((method == Method::Post).then_some("{}"));
        let mut request = request(method, path, HOST, Some(&self.token), body);
        let kind = match path {
            "/api/terminal/image" => Some("image/png"),
            "/api/terminal/file" => Some("application/octet-stream"),
            _ => None,
        };
        if let Some(kind) = kind {
            for (name, value) in &mut request.headers {
                if name == "content-type" {
                    kind.clone_into(value);
                }
            }
        }
        let response = self.api.handle(&request, self.now, 1_700_000_000);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    fn calls(&self) -> usize {
        self.stub.calls.lock().unwrap().len()
    }
}

fn waiting(answer: &(u16, Value)) -> bool {
    answer.0 == 503 && answer.1["error"] == "waiting_for_login"
}

fn sample(spec: &RouteSpec) -> String {
    spec.path
        .split('/')
        .map(|segment| if is_param(segment) { "1" } else { segment })
        .collect::<Vec<_>>()
        .join("/")
}

fn rows() -> impl Iterator<Item = &'static RouteSpec> {
    TABLES.iter().flat_map(|table| table.specs.iter())
}

#[test]
fn before_login_only_rows_marked_allow_answer_and_after_login_none_waits() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let mut refused = 0;
    for spec in rows() {
        // Answered before the token, or by `reply`, not by the router.
        if matches!(spec.path, "/api/pair" | "/api/peer/hello" | "/api/stream") {
            continue;
        }
        let path = sample(spec);
        let phone = Phone::new();
        phone.login.set(LoginState::WaitingForLogin);
        let before = phone.calls();
        let answer = phone.send(spec.method, &path, None);
        if spec.pre_login == PreLogin::Allow {
            assert!(!waiting(&answer), "{spec:?}: {answer:?}");
        } else {
            refused += 1;
            assert!(waiting(&answer), "{spec:?}: {answer:?}");
            assert_eq!(phone.calls(), before, "{spec:?} reached the app");
        }
        phone.login.set(LoginState::LoggedIn);
        let answer = phone.send(spec.method, &path, None);
        assert!(!waiting(&answer), "{spec:?} after login: {answer:?}");
    }
    assert!(refused > 0);
}

#[test]
fn a_group_path_asked_with_another_method_waits_like_its_strictest_spec() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = Phone::new();
    phone.login.set(LoginState::WaitingForLogin);
    // `/api/tasks` reads before login, but asked with a method it has no
    // row for it is the strictest spec, which waits.
    for (method, path) in [
        (Method::Post, "/api/cleanup"),
        (Method::Get, "/api/tasks/7/cancel"),
    ] {
        let answer = phone.send(method, path, None);
        assert!(waiting(&answer), "{method:?} {path}: {answer:?}");
    }
}

#[test]
fn before_login_command_runs_only_what_acts_on_herdr() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = Phone::new();
    for &(name, command) in desk::ALLOWED {
        let body = json!({ "command": name }).to_string();
        phone.login.set(LoginState::WaitingForLogin);
        let answer = phone.send(Method::Post, "/api/command", Some(&body));
        assert_eq!(
            waiting(&answer),
            !desk::runs_before_login(command),
            "{name}: {answer:?}"
        );
        phone.login.set(LoginState::LoggedIn);
        let answer = phone.send(Method::Post, "/api/command", Some(&body));
        assert!(!waiting(&answer), "{name} after login: {answer:?}");
    }
    // Commands that open a popup or dialog on the computer wait.
    for name in [
        "new_worktree",
        "palette",
        "resume_palette",
        "settings",
        "worktree_notes",
    ] {
        let command = desk::command(name).unwrap();
        assert!(!desk::runs_before_login(command), "{name}");
    }
}

#[test]
fn before_login_only_a_code_issued_over_ssh_pairs() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = Phone::new();
    phone.login.set(LoginState::WaitingForLogin);
    let pair = |digits: &str, listener: Listener| {
        let body = json!({ "code": digits, "name": "Other" }).to_string();
        let mut request = request(Method::Post, "/api/pair", HOST, None, Some(&body));
        request.listener = listener;
        phone.api.handle(&request, phone.now, 1_700_000_000).status
    };
    let screen = phone.store.begin_pairing(phone.now).unwrap();
    assert_eq!(pair(&screen.digits, Listener::Main), 401);
    assert_eq!(pair(&screen.digits, Listener::Peer), 401);
    let ssh = phone
        .store
        .begin_ssh_pairing(phone.now, 1_700_000_000, None)
        .unwrap();
    assert_eq!(pair(&ssh.digits, Listener::Peer), 200);
}

#[test]
fn nothing_a_client_sends_flips_the_login() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = Phone::new();
    phone.login.set(LoginState::WaitingForLogin);
    for (method, path) in [
        (Method::Post, "/api/app/focus"),
        (Method::Get, "/api/app/state"),
    ] {
        let _ = phone.send(method, path, Some(r#"{"show": true}"#));
        assert_eq!(phone.login.state(), LoginState::WaitingForLogin, "{path}");
    }
}

#[test]
fn the_overview_says_when_the_computer_waits_for_login() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = Phone::new();
    let (status, body) = phone.send(Method::Get, "/api/overview", None);
    assert_eq!(status, 200, "{body}");
    assert_eq!(body.get("login"), None);
    phone.login.set(LoginState::WaitingForLogin);
    let (status, body) = phone.send(Method::Get, "/api/overview", None);
    assert_eq!((status, &body["login"]), (200, &json!("waiting")), "{body}");
}

#[test]
fn a_session_logging_out_is_no_longer_a_login() {
    let user = "DISPLAY=3\n";
    let closing = format!("{}STATE=closing\n", session("wayland", "1", UID));
    let active = format!("{}STATE=active\n", session("wayland", "1", UID));
    assert_eq!(
        state_of(Some(user), UID, |_| Some(closing)),
        LoginState::WaitingForLogin
    );
    assert_eq!(
        state_of(Some(user), UID, |_| Some(active)),
        LoginState::LoggedIn
    );
}

#[test]
fn with_remote_control_off_before_login_only_the_health_check_answers() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = Phone::new();
    phone.login.set(LoginState::WaitingForLogin);
    phone.login.set_remote_before_login(false);
    assert!(waiting(&phone.send(Method::Get, "/api/overview", None)));
    assert_eq!(phone.send(Method::Get, "/api/health", None).0, 200);
    let ssh = phone
        .store
        .begin_ssh_pairing(phone.now, 1_700_000_000, None)
        .unwrap();
    let body = json!({ "code": ssh.digits, "name": "Other" }).to_string();
    let mut pair = request(Method::Post, "/api/pair", HOST, None, Some(&body));
    pair.listener = Listener::Peer;
    assert_eq!(
        phone.api.handle(&pair, phone.now, 1_700_000_000).status,
        503
    );
    // The switch on answers again; logging in answers whatever it says.
    phone.login.set_remote_before_login(true);
    assert!(!waiting(&phone.send(Method::Get, "/api/overview", None)));
    phone.login.set_remote_before_login(false);
    phone.login.set(LoginState::LoggedIn);
    assert!(!waiting(&phone.send(Method::Get, "/api/overview", None)));
}
