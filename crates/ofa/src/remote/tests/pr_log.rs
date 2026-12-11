#![allow(clippy::unwrap_used)]

use crate::remote::{
    api::{Api, Backend, Failure, Image},
    config::Settings,
    devices::Store,
    http::{Method, Request},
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

#[derive(Default)]
struct PrLogStub {
    requested: Mutex<Option<usize>>,
    reply: Mutex<Option<Result<Value, Failure>>>,
}

impl Backend for PrLogStub {
    fn pr_log(&self, index: usize) -> Result<Value, Failure> {
        *self.requested.lock().unwrap() = Some(index);
        self.reply.lock().unwrap().take().unwrap_or_else(|| {
            Ok(json!({
                "check": "ci / build",
                "excerpt": "error[E0425]: cannot find value `x`",
                "truncated": true,
            }))
        })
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

fn fixture() -> (Api, Arc<PrLogStub>, String) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    std::mem::forget(dir);
    let stub = Arc::new(PrLogStub::default());
    let api = Api::new(Settings::default(), store.clone(), stub.clone());
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let pair = api.handle(
        &request(
            Method::Post,
            "/api/pair",
            None,
            Some(&json!({ "code": code.digits, "name": "Phone" }).to_string()),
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
fn get_pr_check_log_returns_stubbed_excerpt() {
    let (api, stub, token) = fixture();
    let resp = api.handle(
        &request(Method::Get, "/api/pr/checks/0/log", Some(&token), None),
        Instant::now(),
        1,
    );
    assert_eq!(resp.status, 200);
    assert_eq!(*stub.requested.lock().unwrap(), Some(0));
    let body: Value = serde_json::from_slice(&resp.body).unwrap();
    assert_eq!(body["check"], "ci / build");
    assert_eq!(body["truncated"], true);
}

#[test]
fn pr_log_rejects_unauthenticated_wrong_method_bad_index_and_out_of_range() {
    let (api, _, token) = fixture();
    let unauth = api.handle(
        &request(Method::Get, "/api/pr/checks/0/log", None, None),
        Instant::now(),
        1,
    );
    assert_eq!(unauth.status, 401);

    let post = api.handle(
        &request(
            Method::Post,
            "/api/pr/checks/0/log",
            Some(&token),
            Some("{}"),
        ),
        Instant::now(),
        1,
    );
    assert_eq!(post.status, 405);
    assert_eq!(
        serde_json::from_slice::<Value>(&post.body).unwrap()["error"],
        "method"
    );

    let bad_index = api.handle(
        &request(Method::Get, "/api/pr/checks/abc/log", Some(&token), None),
        Instant::now(),
        1,
    );
    assert_eq!(bad_index.status, 400);
    assert_eq!(
        serde_json::from_slice::<Value>(&bad_index.body).unwrap()["error"],
        "bad_request"
    );

    let out_of_range = api.handle(
        &request(Method::Get, "/api/pr/checks/50/log", Some(&token), None),
        Instant::now(),
        1,
    );
    assert_eq!(out_of_range.status, 404);
    assert_eq!(
        serde_json::from_slice::<Value>(&out_of_range.body).unwrap()["error"],
        "not_found"
    );
}

#[test]
fn pr_log_maps_backend_not_found_and_refused() {
    let (api, stub, token) = fixture();
    *stub.reply.lock().unwrap() = Some(Err(Failure::NotFound("Check log unavailable".into())));
    let not_found = api.handle(
        &request(Method::Get, "/api/pr/checks/2/log", Some(&token), None),
        Instant::now(),
        1,
    );
    assert_eq!(not_found.status, 404);

    *stub.reply.lock().unwrap() = Some(Err(Failure::Refused("Sign in to GitHub".into())));
    let refused = api.handle(
        &request(Method::Get, "/api/pr/checks/2/log", Some(&token), None),
        Instant::now(),
        1,
    );
    assert_eq!(refused.status, 409);
}
