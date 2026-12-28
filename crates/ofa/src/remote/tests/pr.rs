//! `GET /api/pr`: the token, the bounds on what remote text reaches the
//! phone, and that the route is not behind the terminal's gate.
use crate::pull_request::{PullRequest, fixture, fixture_with};
use crate::remote::{
    api::{Api, Backend, Failure, Image},
    config::Settings,
    devices::Store,
    http::{Method, Request},
    pr,
    terminal::{Input, Screen},
};
use crate::{controls::Command, navigation::OwnedNavigationTarget};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::Instant,
};

const HOST: &str = "127.0.0.1:7878";

/// Answers `/api/pr` with whatever it holds.
struct Prs(Mutex<Value>);

impl Backend for Prs {
    fn pull_request(&self) -> Result<Value, Failure> {
        Ok(self.0.lock().unwrap().clone())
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
    now: Instant,
    token: String,
    _dir: tempfile::TempDir,
}

/// A paired phone on settings that leave the terminal off, as by default.
fn phone(answer: Value) -> Phone {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let api = Api::new(
        Settings::default(),
        store.clone(),
        Arc::new(Prs(Mutex::new(answer))),
    );
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let body = json!({ "code": code.digits, "name": "Phone" }).to_string();
    let paired = api.handle(
        &request(Method::Post, "/api/pair", None, Some(&body)),
        now,
        1,
    );
    let paired: Value = serde_json::from_slice(&paired.body).unwrap();
    Phone {
        api,
        now,
        token: paired["token"].as_str().unwrap().to_owned(),
        _dir: dir,
    }
}

fn request(method: Method, path: &str, token: Option<&str>, body: Option<&str>) -> Request {
    let mut headers = vec![("host".to_owned(), HOST.to_owned())];
    if let Some(token) = token {
        headers.push(("authorization".to_owned(), format!("Bearer {token}")));
    }
    if method == Method::Post {
        headers.push(("content-type".to_owned(), "application/json".to_owned()));
        headers.push(("x-ofa-remote".to_owned(), "1".to_owned()));
    }
    Request {
        body: body.unwrap_or("").as_bytes().to_vec(),
        headers,
        method,
        path: path.to_owned(),
        listener: crate::remote::http::Listener::Main,
        peer: None,
    }
}

impl Phone {
    fn call(&self, method: Method, token: Option<&str>) -> (u16, Value) {
        let response = self
            .api
            .handle(&request(method, "/api/pr", token, None), self.now, 1);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }
}

fn check(name: &str, conclusion: &str) -> Value {
    json!({ "__typename": "CheckRun", "name": name, "status": "COMPLETED", "conclusion": conclusion })
}

fn body_of(pr: &PullRequest) -> Value {
    pr::body(pr)
}

#[test]
fn the_pull_request_is_served_to_a_paired_phone_without_the_terminal() {
    let phone = phone(body_of(&fixture().unwrap()));
    let (status, body) = phone.call(Method::Get, Some(&phone.token));
    assert_eq!(status, 200);
    assert_eq!(body["number"], 8);
    assert_eq!(body["head"], "feature");
}

#[test]
fn no_pull_request_is_null() {
    let phone = phone(Value::Null);
    let (status, body) = phone.call(Method::Get, Some(&phone.token));
    assert_eq!((status, body), (200, Value::Null));
}

#[test]
fn it_needs_a_token_and_a_get() {
    let phone = phone(Value::Null);
    assert_eq!(phone.call(Method::Get, None).0, 401);
    assert_eq!(phone.call(Method::Get, Some("nope")).0, 401);
    let (status, body) = phone.call(Method::Post, Some(&phone.token));
    assert_eq!((status, body["error"].as_str()), (405, Some("method")));
}

#[test]
fn the_body_reports_state_counts_and_each_checks_link() {
    let body = body_of(&fixture().unwrap());
    assert_eq!(body["state"], "open");
    assert_eq!(body["review"], "review_required");
    assert_eq!(
        body["counts"],
        json!({ "passed": 1, "failed": 1, "pending": 1, "skipped": 0 })
    );
    // A failure first, then what is running, then what passed.
    let names: Vec<&str> = body["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|check| check["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["ci/lint", "build", "test"]);
    assert_eq!(body["checks"][0]["outcome"], "failed");
    assert_eq!(body["checks"][0]["url"], "https://ci.example/lint/1");
    assert!(body["checks"][1].get("url").is_none());
    assert_eq!(body["checks_truncated"], false);
}

#[test]
fn at_most_fifty_checks_go_out_failures_first_and_the_counts_cover_all() {
    let mut checks: Vec<Value> = (0..70)
        .map(|n| check(&format!("ok {n}"), "SUCCESS"))
        .collect();
    checks.push(check("late failure", "FAILURE"));
    let pr = fixture_with("t", Value::Array(checks)).unwrap();
    let body = body_of(&pr);
    let listed = body["checks"].as_array().unwrap();
    assert_eq!(listed.len(), 50);
    assert_eq!(listed[0]["name"], "late failure");
    assert_eq!(body["checks_truncated"], true);
    assert_eq!(body["counts"]["passed"], 70);
    assert_eq!(body["counts"]["failed"], 1);
}

#[test]
fn long_text_is_clipped() {
    let pr = fixture_with(
        &"t".repeat(400),
        json!([check(&"n".repeat(300), "SUCCESS")]),
    )
    .unwrap();
    let body = body_of(&pr);
    assert_eq!(body["title"].as_str().unwrap().chars().count(), 200);
    assert_eq!(
        body["checks"][0]["name"].as_str().unwrap().chars().count(),
        128
    );
}
