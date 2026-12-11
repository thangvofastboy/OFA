#![allow(clippy::unwrap_used)]

use crate::remote::{
    api::{Api, Backend, Failure},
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
const PATH: &str = "/api/agents/favorite";

#[derive(Default)]
struct FavoriteStub {
    calls: Mutex<Vec<(String, bool)>>,
    failure: Mutex<Option<Failure>>,
}

impl Backend for FavoriteStub {
    fn favorite(&self, pane_id: &str, favorite: bool) -> Result<Value, Failure> {
        self.calls
            .lock()
            .unwrap()
            .push((pane_id.to_owned(), favorite));
        match self.failure.lock().unwrap().take() {
            Some(failure) => Err(failure),
            None => Ok(json!({ "pane_id": pane_id, "favorite": favorite })),
        }
    }
    fn agents(&self) -> Result<Value, Failure> {
        Ok(json!({ "agents": [{ "pane_id": "p1", "favorite": true }] }))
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

fn fixture() -> (Api, Arc<FavoriteStub>, String) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_path_buf())));
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let (token, _) = store.redeem(&code.digits, "phone", now, 1000).unwrap();
    let stub = Arc::new(FavoriteStub::default());
    let settings = Settings {
        port: 7878,
        ..Default::default()
    };
    let api = Api::new(settings, store, stub.clone());
    (api, stub, token)
}

fn req(method: Method, path: &str, token: Option<&str>, body: Vec<u8>) -> Request {
    let mut headers = vec![("host".into(), HOST.into())];
    if let Some(t) = token {
        headers.push(("authorization".into(), format!("Bearer {t}")));
    }
    if method == Method::Post {
        headers.push(("content-type".into(), "application/json".into()));
        headers.push(("x-ofa-remote".into(), "1".into()));
    }
    Request {
        method,
        path: path.into(),
        headers,
        body,
        peer: Some(IpAddr::V4(Ipv4Addr::LOCALHOST)),
    }
}

#[test]
fn requires_auth_post_method_and_valid_bounded_body() {
    let (api, stub, token) = fixture();
    let now = Instant::now();

    // Unauthenticated
    let res = api.handle(
        &req(
            Method::Post,
            PATH,
            None,
            br#"{"pane_id":"p1","favorite":true}"#.to_vec(),
        ),
        now,
        1000,
    );
    assert_eq!(res.status, 401);

    // Wrong method -> 405
    let res = api.handle(&req(Method::Get, PATH, Some(&token), Vec::new()), now, 1000);
    assert_eq!(res.status, 405);

    // Oversized or bad JSON or invalid pane_id -> 400
    for bad in [
        br#"{}"#.to_vec(),
        br#"{"pane_id":"","favorite":true}"#.to_vec(),
        br#"{"pane_id":"bad/id","favorite":true}"#.to_vec(),
        br#"{"pane_id":"p1","favorite":true,"extra":1}"#.to_vec(),
        vec![b' '; 1025],
    ] {
        let res = api.handle(&req(Method::Post, PATH, Some(&token), bad), now, 1000);
        assert_eq!(res.status, 400);
    }

    // Valid call reaches backend
    let res = api.handle(
        &req(
            Method::Post,
            PATH,
            Some(&token),
            br#"{"pane_id":"w1:p2","favorite":true}"#.to_vec(),
        ),
        now,
        1000,
    );
    assert_eq!(res.status, 200);
    assert_eq!(
        stub.calls.lock().unwrap().as_slice(),
        &[("w1:p2".to_owned(), true)]
    );

    // Unknown pane -> 404
    *stub.failure.lock().unwrap() = Some(Failure::NotFound("Agent pane gone not found".into()));
    let res = api.handle(
        &req(
            Method::Post,
            PATH,
            Some(&token),
            br#"{"pane_id":"gone","favorite":true}"#.to_vec(),
        ),
        now,
        1000,
    );
    assert_eq!(res.status, 404);
}
