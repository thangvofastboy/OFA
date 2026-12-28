//! `GET /api/pr/log/<index>`: only a listed GitHub Actions check of the pull
//! request's own repository has a log, the index is bounded, and failures
//! keep their meaning. The fetch itself is `github::check_log`'s.
use crate::pull_request::{PullRequest, fixture_with};
use crate::remote::{
    api::{Api, Backend, Failure, Image},
    config::Settings,
    devices::Store,
    http::{Method, Request},
    pr,
    terminal::{Input, Screen},
};
use crate::{controls::Command, navigation::OwnedNavigationTarget, pull_request::MergeMethod};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex, mpsc},
    time::Instant,
};

const HOST: &str = "127.0.0.1:7878";

/// Answers the pull request calls from what a test put in, and records them.
#[derive(Default)]
pub(super) struct Prs {
    pub(super) answer: Mutex<Option<Result<Value, pr::Error>>>,
    pub(super) calls: Mutex<Vec<String>>,
    /// Set, a merge says it started and waits for a word before answering.
    pub(super) hold: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
}

impl Prs {
    fn reply(&self, call: String) -> Result<Value, pr::Error> {
        self.calls.lock().unwrap().push(call);
        self.answer.lock().unwrap().take().unwrap_or(Ok(json!({})))
    }
}

impl Backend for Prs {
    fn pull_request(&self) -> Result<Value, Failure> {
        Ok(json!({ "number": 8 }))
    }
    fn pr_log(&self, index: usize) -> Result<Value, pr::Error> {
        self.reply(format!("log {index}"))
    }
    fn pr_merge(&self, head: &str, method: MergeMethod, device: &str) -> Result<Value, pr::Error> {
        let hold = self.hold.lock().unwrap().take();
        if let Some((started, release)) = hold {
            started.send(()).unwrap();
            release.recv().unwrap();
        }
        self.reply(format!("merge {head} {method:?} {device}"))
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

pub(super) struct Phone {
    pub(super) api: Arc<Api>,
    pub(super) prs: Arc<Prs>,
    pub(super) token: String,
    now: Instant,
    _dir: tempfile::TempDir,
}

/// A phone named "Phone", paired on `settings`.
pub(super) fn phone(settings: Settings) -> Phone {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let prs = Arc::new(Prs::default());
    let api = Arc::new(Api::new(settings, store.clone(), prs.clone()));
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
        prs,
        token: paired["token"].as_str().unwrap().to_owned(),
        now,
        _dir: dir,
    }
}

pub(super) fn request(
    method: Method,
    path: &str,
    token: Option<&str>,
    body: Option<&str>,
) -> Request {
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
    pub(super) fn call(&self, method: Method, path: &str, body: Option<&str>) -> (u16, Value) {
        let response =
            self.api
                .handle(&request(method, path, Some(&self.token), body), self.now, 1);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    pub(super) fn answer(&self, answer: Result<Value, pr::Error>) {
        *self.prs.answer.lock().unwrap() = Some(answer);
    }

    pub(super) fn calls(&self) -> Vec<String> {
        self.prs.calls.lock().unwrap().clone()
    }
}

fn run(name: &str, conclusion: &str, url: &str) -> Value {
    json!({
        "__typename": "CheckRun", "name": name, "status": "COMPLETED",
        "conclusion": conclusion, "detailsUrl": url
    })
}

/// A passed Actions job, a failed one, and a failed check of another CI.
fn checks() -> PullRequest {
    fixture_with(
        "t",
        json!([
            run("unit", "SUCCESS", "https://github.com/example/project/actions/runs/1/job/3"),
            run("build", "FAILURE", "https://github.com/example/project/actions/runs/1/job/2?pr=8"),
            {"__typename": "StatusContext", "context": "lint", "state": "FAILURE",
             "targetUrl": "https://ci.example/lint/1"},
            run("forked", "FAILURE", "https://github.com/other/project/actions/runs/1/job/9"),
        ]),
    )
    .unwrap()
}

#[test]
fn a_check_is_named_by_its_place_in_the_list_the_phone_was_sent() {
    let pr = checks();
    let names: Vec<Value> = pr::body(&pr)["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|check| check["name"].clone())
        .collect();
    assert_eq!(names, ["build", "lint", "forked", "unit"]);
    assert_eq!(
        pr::log_job(&pr, 0).unwrap(),
        pr::Job {
            check: "build".into(),
            id: 2,
            owner: "example".into(),
            repo: "project".into(),
        }
    );
    assert_eq!(pr::log_job(&pr, 3).unwrap().id, 3);
}

#[test]
fn only_actions_jobs_of_its_own_repository_have_a_log() {
    let pr = checks();
    let logs: Vec<Value> = pr::body(&pr)["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|check| check["log"].clone())
        .collect();
    assert_eq!(logs, [true, false, false, true]);
    assert!(matches!(pr::log_job(&pr, 1), Err(pr::Error::NoLog)));
    assert!(matches!(pr::log_job(&pr, 2), Err(pr::Error::NoLog)));
    assert!(matches!(pr::log_job(&pr, 4), Err(pr::Error::NoLog)));
    assert!(matches!(
        pr::log_job(&pr, usize::MAX),
        Err(pr::Error::NoLog)
    ));
}

/// The terminal on, on loopback: the gate a log read passes needs no key.
fn terminal() -> Settings {
    Settings {
        allow_terminal: true,
        ..Settings::default()
    }
}

#[test]
fn a_log_is_as_private_as_the_terminal() {
    let phone = phone(Settings::default());
    let (status, body) = phone.call(Method::Get, "/api/pr/log/0", None);
    assert_eq!(
        (status, body["error"].as_str()),
        (403, Some("terminal_disabled"))
    );
    assert!(phone.calls().is_empty());
}

#[test]
fn the_route_passes_the_index_and_returns_the_excerpt() {
    let phone = phone(terminal());
    let excerpt = json!({ "check": "build", "excerpt": "##[error]boom", "truncated": true });
    phone.answer(Ok(excerpt.clone()));
    assert_eq!(
        phone.call(Method::Get, "/api/pr/log/0", None),
        (200, excerpt)
    );
    assert_eq!(phone.calls(), ["log 0"]);
}

#[test]
fn a_bad_index_is_refused_before_the_app_hears_of_it() {
    let phone = phone(terminal());
    for path in [
        "/api/pr/log/",
        "/api/pr/log/x",
        "/api/pr/log/+1",
        "/api/pr/log/-1",
        "/api/pr/log/1000",
        "/api/pr/log/99999999999999999999999",
    ] {
        let (status, body) = phone.call(Method::Get, path, None);
        assert_eq!(
            (status, body["error"].as_str()),
            (400, Some("bad_request")),
            "{path}"
        );
    }
    assert!(phone.calls().is_empty());
}

#[test]
fn it_needs_a_token_and_a_get() {
    let phone = phone(terminal());
    let response = phone.api.handle(
        &request(Method::Get, "/api/pr/log/0", None, None),
        phone.now,
        1,
    );
    assert_eq!(response.status, 401);
    assert_eq!(phone.call(Method::Post, "/api/pr/log/0", Some("{}")).0, 405);
}

#[test]
fn failures_keep_their_meaning() {
    let phone = phone(terminal());
    let cases = [
        (pr::Error::NoLog, 404, "not_found"),
        (pr::Error::NoPullRequest, 404, "not_found"),
        (pr::Error::App(Failure::Busy), 503, "busy"),
        (
            pr::Error::GitHub(Box::new(crate::Error::GitHubStatus(500))),
            502,
            "github",
        ),
    ];
    for (failure, status, code) in cases {
        phone.answer(Err(failure));
        let (got, body) = phone.call(Method::Get, "/api/pr/log/0", None);
        assert_eq!((got, body["error"].as_str()), (status, Some(code)));
    }
}
