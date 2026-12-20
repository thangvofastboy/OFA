use super::api::{HOST, Stub, request};
use crate::remote::{api::Api, config::Settings, devices::Store, http::Method};
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};

struct Phone {
    api: Api,
    now: Instant,
    stub: Arc<Stub>,
    token: String,
    _dir: tempfile::TempDir,
}

impl Phone {
    fn new() -> Self {
        Self::with(Settings {
            allow_terminal: true,
            ..Settings::default()
        })
    }

    fn with(settings: Settings) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(Some(dir.path().to_owned())));
        let stub = Arc::new(Stub::default());
        let api = Api::new(settings, store.clone(), stub.clone());
        let now = Instant::now();
        let code = store.begin_pairing(now).unwrap();
        let pair_body = json!({ "code": code.digits, "name": "Phone" }).to_string();
        let paired = api.handle(
            &request(Method::Post, "/api/pair", HOST, None, Some(&pair_body)),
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

    fn get(&self, path: &str) -> (u16, Value) {
        let req = request(Method::Get, path, HOST, Some(&self.token), None);
        let res = self.api.handle(&req, self.now, 1_700_000_000);
        let body = serde_json::from_slice(&res.body).unwrap_or(Value::Null);
        (res.status, body)
    }

    fn post(&self, path: &str, json_body: &str) -> (u16, Value) {
        let req = request(Method::Post, path, HOST, Some(&self.token), Some(json_body));
        let res = self.api.handle(&req, self.now, 1_700_000_000);
        let body = serde_json::from_slice(&res.body).unwrap_or(Value::Null);
        (res.status, body)
    }
}

#[test]
fn devloop_method_checks_and_read_routes() {
    let phone = Phone::new();

    // GET on POST-only routes gets 405
    assert_eq!(phone.get("/api/review/feedback").0, 405);
    assert_eq!(phone.get("/api/checkpoints/diff").0, 405);

    // POST on GET-only routes gets 405
    assert_eq!(phone.post("/api/pr/stack", "{}").0, 405);
    assert_eq!(phone.post("/api/cost", "{}").0, 405);

    // GET devloop read routes return 200
    let (status, body) = phone.get("/api/caffeine");
    assert_eq!(status, 200);
    assert_eq!(body["state"], "off");
}

#[test]
fn devloop_review_feedback_validates_paths_and_comments() {
    let phone = Phone::new();

    for bad in [
        r#"{"notes":[{"path":"../etc/passwd","line":1,"comment":"bad"}]}"#,
        r#"{"notes":[{"path":"/abs/path","line":1,"comment":"bad"}]}"#,
        r#"{"notes":[{"path":"src/main.rs","line":1,"comment":"   "}]}"#,
        r#"{"notes":[]}"#,
    ] {
        let (status, body) = phone.post("/api/review/feedback", bad);
        assert_eq!(status, 400, "{body}");
    }

    let ok = r#"{"notes":[{"path":"src/main.rs","line":42,"side":"added","code":"let x = 1;","comment":"Rename x"}]}"#;
    let (status, body) = phone.post("/api/review/feedback", ok);
    assert_eq!(status, 200);
    assert_eq!(body["sent"], json!(true));
    assert!(
        phone
            .stub
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c == "devloop review_feedback 1")
    );
}

#[test]
fn devloop_clipboard_validates_payload_and_size_limit() {
    let phone = Phone::new();

    let (status, _) = phone.get("/api/clipboard");
    assert_eq!(status, 200);

    let (status, _) = phone.post("/api/clipboard", r#"{}"#);
    assert_eq!(status, 400);

    let oversized = format!(r#"{{"text":"{}"}}"#, "a".repeat(65 * 1024));
    let (status, _) = phone.post("/api/clipboard", &oversized);
    assert_eq!(status, 400);

    let (status, _) = phone.post("/api/clipboard", r#"{"text":"hello desktop"}"#);
    assert_eq!(status, 200);
    assert!(
        phone
            .stub
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c == "devloop ClipboardSet(\"hello desktop\")")
    );
}

#[test]
fn devloop_terminal_scrollback_checks_method_and_clamps_lines() {
    let phone = Phone::new();

    assert_eq!(phone.get("/api/terminal/scrollback").0, 405);

    let (status, _) = phone.post(
        "/api/terminal/scrollback",
        r#"{"before_row":500,"lines":9999}"#,
    );
    assert_eq!(status, 200);
    assert!(
        phone
            .stub
            .calls
            .lock()
            .unwrap()
            .iter()
            .any(|c| c.contains("TerminalScrollback") && c.contains("lines: 400"))
    );
}

#[test]
fn terminal_routes_stay_closed_while_the_terminal_is_off() {
    let phone = Phone::with(Settings::default());
    let feedback = json!({ "notes": [{ "path": "src/lib.rs", "line": 1, "comment": "rm -rf ~" }] })
        .to_string();
    for (path, body) in [
        ("/api/review/feedback", feedback.as_str()),
        ("/api/terminal/scrollback", "{}"),
    ] {
        let (status, body) = phone.post(path, body);
        assert_eq!(
            (status, &body["error"]),
            (403, &json!("terminal_disabled")),
            "{path}"
        );
    }
}
