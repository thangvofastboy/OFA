//! `POST /api/control`: bounded words, parsed and classified, run with a
//! context of no pane and only an open checkout's folder.
use super::api::{HOST, Stub, request};
use crate::remote::{
    api::Api,
    config::Settings,
    devices::Store,
    http::{Method, Response},
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};

pub(super) struct Phone {
    api: Api,
    now: Instant,
    pub(super) stub: Arc<Stub>,
    token: String,
    _dir: tempfile::TempDir,
}

impl Phone {
    pub(super) fn new(allow_terminal: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(Some(dir.path().to_owned())));
        let stub = Arc::new(Stub::default());
        let settings = Settings {
            enabled: true,
            allow_terminal,
            ..Settings::default()
        };
        let api = Api::new(settings, store.clone(), stub.clone());
        let now = Instant::now();
        let code = store.begin_pairing(now).unwrap();
        let body = json!({ "code": code.digits, "name": "Phone\u{7}" }).to_string();
        let paired = api.handle(
            &request(Method::Post, "/api/pair", HOST, None, Some(&body)),
            now,
            1_700_000_000,
        );
        let paired: Value = serde_json::from_slice(&paired.body).unwrap();
        Self {
            api,
            now,
            stub,
            token: paired["token"].as_str().unwrap().to_owned(),
            _dir: dir,
        }
    }

    fn raw(&self, body: &str) -> Response {
        let request = request(
            Method::Post,
            "/api/control",
            HOST,
            Some(&self.token),
            Some(body),
        );
        self.api.handle(&request, self.now, 1_700_000_000)
    }

    pub(super) fn run(&self, words: &[&str]) -> (u16, Value) {
        let response = self.raw(&json!({ "args": words }).to_string());
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    fn ran(&self) -> usize {
        self.stub.controls.lock().unwrap().len()
    }
}

pub(super) fn refused(answer: &(u16, Value), code: &str) -> bool {
    answer.0 == 403 && answer.1["error"] == code
}

#[test]
fn a_read_runs_with_no_pane_workspace_or_folder_of_the_app() {
    let phone = Phone::new(false);
    let answer = phone.run(&["status"]);
    assert_eq!(answer, (200, json!({ "ran": true })));
    let controls = phone.stub.controls.lock().unwrap();
    let relayed = &controls[0];
    assert_eq!(relayed.command, "Status");
    assert_eq!(relayed.base_dir, None);
    assert_eq!(relayed.caller, crate::control::Caller::default());
    // The bell in the name is dropped, never shown.
    assert_eq!(relayed.device, "Phone");
}

#[test]
fn bodies_and_words_are_bounded() {
    let phone = Phone::new(false);
    let many = vec!["x"; 65];
    assert_eq!(phone.run(&many).0, 400);
    assert_eq!(phone.run(&[]).0, 400);
    let long = format!("{{\"args\": [\"{}\"]}}", "a".repeat(5000));
    assert_eq!(phone.raw(&long).status, 413);
    assert_eq!(
        phone
            .raw("{\"args\": [\"status\"], \"confirmed\": true}")
            .status,
        400
    );
    let ticket = phone.raw("{\"args\": [\"app\", \"quit\"], \"ticket\": \"t\"}");
    assert_eq!(ticket.status, 403);
    assert_eq!(phone.run(&["--headless"]).0, 400);
    assert_eq!(phone.run(&["no-such-command"]).0, 400);
    assert_eq!(phone.ran(), 0);
}

#[test]
fn refused_and_confirmed_classes_never_run() {
    let phone = Phone::new(true);
    assert!(refused(&phone.run(&["remote", "status"]), "remote_family"));
    assert!(refused(&phone.run(&["app", "quit"]), "confirm_on_computer"));
    assert!(refused(&phone.run(&["pr", "merge"]), "confirm_on_computer"));
    assert!(refused(
        &phone.run(&["tab", "close", "3"]),
        "use_typed_route"
    ));
    assert!(refused(&phone.run(&["events", "--follow"]), "follows"));
    assert!(refused(&phone.run(&["search", "file", "x"]), "needs_repo"));
    assert_eq!(phone.ran(), 0);
}

#[test]
fn terminal_commands_pass_the_terminal_gate() {
    let off = Phone::new(false);
    assert!(refused(
        &off.run(&["routine", "run", "nightly"]),
        "terminal_disabled"
    ));
    assert_eq!(off.ran(), 0);
    let on = Phone::new(true);
    assert_eq!(on.run(&["routine", "run", "nightly"]).0, 200);
    assert_eq!(on.ran(), 1);
}

#[test]
fn a_repo_must_be_a_checkout_open_in_a_pane() {
    let phone = Phone::new(false);
    let checkout = tempfile::tempdir().unwrap();
    std::fs::create_dir(checkout.path().join(".git")).unwrap();
    std::fs::create_dir(checkout.path().join("src")).unwrap();
    let repo = checkout.path().to_str().unwrap();
    let list = ["lessons", "list", "--repo", repo];
    assert!(refused(&phone.run(&list), "not_open_checkout"));
    phone
        .stub
        .open
        .lock()
        .unwrap()
        .push(checkout.path().join("src"));
    assert_eq!(phone.run(&list).0, 200);
    let relayed = &phone.stub.controls.lock().unwrap()[0];
    assert_eq!(
        relayed.base_dir.as_deref(),
        Some(checkout.path().canonicalize().unwrap().as_path())
    );
    // Open, but not a checkout; and a relative path.
    let plain = tempfile::tempdir().unwrap();
    phone
        .stub
        .open
        .lock()
        .unwrap()
        .push(plain.path().to_owned());
    let plain = plain.path().to_str().unwrap();
    assert!(refused(
        &phone.run(&["lessons", "list", "--repo", plain]),
        "not_open_checkout"
    ));
    assert!(refused(
        &phone.run(&["lessons", "list", "--repo", "src"]),
        "not_open_checkout"
    ));
}
