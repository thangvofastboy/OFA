//! Creating a tab from the phone with an optional name: auth, terminal gate,
//! name validation, command restrictions, and backend failure mapping.
use crate::remote::{
    api::{Api, Backend, Failure},
    config::Settings,
    devices::Store,
    http::{Method, Request},
    tab_rename::MAX_TAB_NAME,
    terminal::{Input, Screen},
};
use crate::{controls::Command, navigation::OwnedNavigationTarget};
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex},
    time::Instant,
};

const HOST: &str = "127.0.0.1:7878";
const PATH: &str = "/api/command";

#[derive(Default)]
struct Creates {
    tabs: Mutex<Vec<Option<String>>>,
    runs: Mutex<Vec<Command>>,
    failure: Mutex<Option<Failure>>,
}

impl Backend for Creates {
    fn create_tab(&self, name: Option<&str>) -> Result<Value, Failure> {
        self.tabs.lock().unwrap().push(name.map(str::to_owned));
        match self.failure.lock().unwrap().take() {
            Some(failure) => Err(failure),
            None => Ok(json!({ "queued": true })),
        }
    }
    fn run(&self, command: Command) -> Result<Value, Failure> {
        self.runs.lock().unwrap().push(command);
        match self.failure.lock().unwrap().take() {
            Some(failure) => Err(failure),
            None => Ok(json!({ "queued": true })),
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
    creates: Arc<Creates>,
    now: Instant,
    token: String,
    _dir: tempfile::TempDir,
}

fn phone(allow_terminal: bool) -> Phone {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let creates = Arc::new(Creates::default());
    let settings = Settings {
        allow_terminal,
        bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
        enabled: true,
        ..Settings::default()
    };
    let api = Api::new(settings, store.clone(), creates.clone());
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let paired = api.handle(
        &request(
            Method::Post,
            None,
            Some(&json!({ "code": code.digits, "name": "Phone" })),
            "/api/pair",
        ),
        now,
        1_700_000_000,
    );
    let paired: Value = serde_json::from_slice(&paired.body).unwrap();
    Phone {
        api,
        creates,
        now,
        token: paired["token"].as_str().unwrap().to_owned(),
        _dir: dir,
    }
}

fn request(method: Method, token: Option<&str>, body: Option<&Value>, path: &str) -> Request {
    let mut headers = vec![("host".to_owned(), HOST.to_owned())];
    if let Some(token) = token {
        headers.push(("authorization".to_owned(), format!("Bearer {token}")));
    }
    if method == Method::Post {
        headers.push(("content-type".to_owned(), "application/json".to_owned()));
        headers.push(("x-ofa-remote".to_owned(), "1".to_owned()));
    }
    Request {
        body: body.map(Value::to_string).unwrap_or_default().into_bytes(),
        headers,
        method,
        path: path.to_owned(),
        listener: crate::remote::http::Listener::Main,
        peer: None,
    }
}

impl Phone {
    fn command(&self, body: &Value) -> (u16, Value) {
        self.send(request(Method::Post, Some(&self.token), Some(body), PATH))
    }

    fn send(&self, request: Request) -> (u16, Value) {
        let response = self.api.handle(&request, self.now, 1_700_000_000);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    fn tabs(&self) -> Vec<Option<String>> {
        self.creates.tabs.lock().unwrap().clone()
    }

    fn runs(&self) -> Vec<Command> {
        self.creates.runs.lock().unwrap().clone()
    }
}

#[test]
fn tab_creation_works_without_a_name_or_with_null() {
    let phone = phone(true);
    for body in [
        json!({ "command": "tab" }),
        json!({ "command": "tab", "name": null }),
    ] {
        let (status, answer) = phone.command(&body);
        assert_eq!((status, &answer["queued"]), (200, &json!(true)));
    }
    assert_eq!(phone.tabs(), [None, None]);
    assert!(phone.runs().is_empty());
}

#[test]
fn tab_creation_trims_and_accepts_unicode_names_up_to_the_limit() {
    let phone = phone(true);
    let (status, answer) = phone.command(&json!({ "command": "tab", "name": "  API tests \n" }));
    assert_eq!((status, &answer["queued"]), (200, &json!(true)));

    let longest = "đ".repeat(MAX_TAB_NAME);
    let (status, _) = phone.command(&json!({ "command": "tab", "name": longest }));
    assert_eq!(status, 200);

    assert_eq!(phone.tabs(), [Some("API tests".to_owned()), Some(longest)]);
}

#[test]
fn invalid_tab_names_are_rejected_before_reaching_the_backend() {
    let phone = phone(true);
    let too_long = "x".repeat(MAX_TAB_NAME + 1);
    for bad in [
        json!({ "command": "tab", "name": "" }),
        json!({ "command": "tab", "name": "  \t " }),
        json!({ "command": "tab", "name": 42 }),
        json!({ "command": "tab", "name": "a\nb" }),
        json!({ "command": "tab", "name": "a\u{1b}[31mb" }),
        json!({ "command": "tab", "name": "a\u{7f}b" }),
        json!({ "command": "tab", "name": too_long }),
    ] {
        let (status, answer) = phone.command(&bad);
        assert_eq!(
            (status, answer["error"].as_str()),
            (400, Some("bad_request")),
            "{bad}"
        );
    }
    assert!(phone.tabs().is_empty());
}

#[test]
fn name_is_rejected_for_non_tab_commands() {
    let phone = phone(true);
    for command in ["workspace", "split_right", "split_down", "next_tab"] {
        let (status, answer) = phone.command(&json!({ "command": command, "name": "Named" }));
        assert_eq!(
            (status, answer["error"].as_str()),
            (400, Some("bad_request")),
            "{command}"
        );
    }
    assert!(phone.tabs().is_empty());
    assert!(phone.runs().is_empty());
}

#[test]
fn tab_creation_requires_auth_and_terminal_gate() {
    let phone = phone(true);
    let (status, _) = phone.send(request(
        Method::Post,
        None,
        Some(&json!({ "command": "tab", "name": "x" })),
        PATH,
    ));
    assert_eq!(status, 401);

    let locked = self::phone(false);
    let (status, answer) = locked.command(&json!({ "command": "tab", "name": "x" }));
    assert_eq!(
        (status, answer["error"].as_str()),
        (403, Some("terminal_disabled"))
    );
    assert!(locked.tabs().is_empty());
}

#[test]
fn tab_creation_preserves_backend_failure_statuses() {
    let phone = phone(true);
    for (failure, expected) in [
        (Failure::Busy, 503),
        (Failure::Unavailable, 504),
        (Failure::Refused("not connected".into()), 409),
    ] {
        *phone.creates.failure.lock().unwrap() = Some(failure);
        let (status, _) = phone.command(&json!({ "command": "tab", "name": "Test" }));
        assert_eq!(status, expected);
    }
}
