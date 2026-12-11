#![allow(clippy::unwrap_used)]

use crate::pull_request::fixture as pr_fixture;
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
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex},
    time::Instant,
};

const HOST: &str = "127.0.0.1:7878";
const VALID_HEAD: &str = "0123456789abcdef0123456789abcdef01234567";

#[derive(Default)]
struct PrMergeStub {
    calls: Mutex<Vec<(String, String, String)>>,
    failure: Mutex<Option<Failure>>,
}

impl Backend for PrMergeStub {
    fn pull_request(&self) -> Result<Value, Failure> {
        Ok(pr::body(&pr_fixture().unwrap()))
    }
    fn pr_merge(&self, head: &str, method: &str, device: &str) -> Result<Value, Failure> {
        self.calls
            .lock()
            .unwrap()
            .push((head.to_owned(), method.to_owned(), device.to_owned()));
        if let Some(failure) = self.failure.lock().unwrap().take() {
            return Err(failure);
        }
        Ok(json!({ "merged": true, "number": 8, "method": method }))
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

fn fixture(allow_merge: bool) -> (Api, Arc<PrMergeStub>, String) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    std::mem::forget(dir);
    let stub = Arc::new(PrMergeStub::default());
    let settings = Settings {
        allow_merge,
        ..Default::default()
    };
    let api = Api::new(settings, store.clone(), stub.clone());
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let pair = api.handle(
        &request(
            Method::Post,
            "/api/pair",
            None,
            Some(&json!({ "code": code.digits, "name": "Pixel 9" }).to_string()),
        ),
        now,
        1,
    );
    let token = serde_json::from_slice::<Value>(&pair.body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned();
    (api, stub, token)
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
        peer: Some(IpAddr::V4(Ipv4Addr::LOCALHOST)),
    }
}

#[test]
fn get_pr_exposes_merge_metadata_and_respects_allow_merge_flag() {
    let (disabled_api, _, disabled_token) = fixture(false);
    let disabled_pr = disabled_api.handle(
        &request(Method::Get, "/api/pr", Some(&disabled_token), None),
        Instant::now(),
        1,
    );
    assert_eq!(disabled_pr.status, 200);
    let body: Value = serde_json::from_slice(&disabled_pr.body).unwrap();
    assert_eq!(body["allow_merge"], false);
    assert!(body.get("head_oid").is_some());
    assert!(body.get("merge_methods").is_some());
    assert!(body.get("mergeable").is_some());
    assert!(body.get("merge_reason").is_some());

    let (enabled_api, _, enabled_token) = fixture(true);
    let enabled_pr = enabled_api.handle(
        &request(Method::Get, "/api/pr", Some(&enabled_token), None),
        Instant::now(),
        1,
    );
    let body: Value = serde_json::from_slice(&enabled_pr.body).unwrap();
    assert_eq!(body["allow_merge"], true);
}

#[test]
fn post_pr_merge_is_forbidden_by_default() {
    let (api, stub, token) = fixture(false);
    let body = json!({ "head": VALID_HEAD, "method": "squash" }).to_string();
    let resp = api.handle(
        &request(Method::Post, "/api/pr/merge", Some(&token), Some(&body)),
        Instant::now(),
        1,
    );
    assert_eq!(resp.status, 403);
    assert_eq!(
        serde_json::from_slice::<Value>(&resp.body).unwrap()["error"],
        "merge_disabled"
    );
    assert!(stub.calls.lock().unwrap().is_empty());
}

#[test]
fn post_pr_merge_validates_payload_when_enabled() {
    let (api, stub, token) = fixture(true);

    for bad_body in [
        "",
        "{}",
        r#"{"head":"abc","method":"squash"}"#,
        &json!({ "head": VALID_HEAD, "method": "fast_forward" }).to_string(),
        &json!({ "head": VALID_HEAD, "method": "squash", "extra": 1 }).to_string(),
    ] {
        let resp = api.handle(
            &request(Method::Post, "/api/pr/merge", Some(&token), Some(bad_body)),
            Instant::now(),
            1,
        );
        assert_eq!(resp.status, 400, "expected 400 for {bad_body}");
    }
    assert!(stub.calls.lock().unwrap().is_empty());
}

#[test]
fn post_pr_merge_forwards_valid_request_and_maps_refused() {
    let (api, stub, token) = fixture(true);
    for method in ["merge", "squash", "rebase"] {
        let body = json!({ "head": VALID_HEAD, "method": method }).to_string();
        let resp = api.handle(
            &request(Method::Post, "/api/pr/merge", Some(&token), Some(&body)),
            Instant::now(),
            1,
        );
        assert_eq!(resp.status, 200);
        let parsed: Value = serde_json::from_slice(&resp.body).unwrap();
        assert_eq!(parsed["merged"], true);
        assert_eq!(parsed["method"], method);
    }
    let calls = stub.calls.lock().unwrap().clone();
    assert_eq!(
        calls,
        vec![
            (
                VALID_HEAD.to_owned(),
                "merge".to_owned(),
                "Pixel 9".to_owned()
            ),
            (
                VALID_HEAD.to_owned(),
                "squash".to_owned(),
                "Pixel 9".to_owned()
            ),
            (
                VALID_HEAD.to_owned(),
                "rebase".to_owned(),
                "Pixel 9".to_owned()
            ),
        ]
    );

    *stub.failure.lock().unwrap() = Some(Failure::Refused("Branch moved".into()));
    let body = json!({ "head": VALID_HEAD, "method": "squash" }).to_string();
    let refused = api.handle(
        &request(Method::Post, "/api/pr/merge", Some(&token), Some(&body)),
        Instant::now(),
        1,
    );
    assert_eq!(refused.status, 409);
}
