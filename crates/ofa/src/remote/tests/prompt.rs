#![allow(clippy::unwrap_used)]

use crate::{
    agent_prompt::{Choice, Choose, Prompt},
    controls::Command,
    navigation::OwnedNavigationTarget,
    remote::{
        api::{Api, Backend, Failure},
        config::Settings,
        devices::Store,
        http::{Method, Request},
        terminal::{Input, Screen},
    },
};
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex},
    time::Instant,
};

const HOST: &str = "127.0.0.1:7878";

#[derive(Default)]
struct PromptStub {
    prompt: Mutex<Option<Prompt>>,
    chosen: Mutex<Option<(String, Choose)>>,
    failure: Mutex<Option<Failure>>,
}

impl Backend for PromptStub {
    fn prompt(&self, _pane_id: &str) -> Result<Option<Prompt>, Failure> {
        if let Some(failure) = self.failure.lock().unwrap().take() {
            return Err(failure);
        }
        Ok(self.prompt.lock().unwrap().clone())
    }
    fn answer_prompt(&self, pane_id: &str, choose: Choose) -> Result<Value, Failure> {
        if let Some(failure) = self.failure.lock().unwrap().take() {
            return Err(failure);
        }
        *self.chosen.lock().unwrap() = Some((pane_id.to_owned(), choose));
        Ok(json!({ "queued": true }))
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

fn fixture(allow_terminal: bool) -> (Api, Arc<PromptStub>, String) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_path_buf())));
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let (token, _) = store.redeem(&code.digits, "phone", now, 1000).unwrap();
    let stub = Arc::new(PromptStub::default());
    let settings = Settings {
        port: 7878,
        allow_terminal,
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
    if matches!(method, Method::Post) {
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
fn prompt_routes_require_terminal_gate_and_forward_choice() {
    let (blocked_api, _, token) = fixture(false);
    let denied = blocked_api.handle(
        &req(
            Method::Get,
            "/api/agents/pane-1/prompt",
            Some(&token),
            vec![],
        ),
        Instant::now(),
        1000,
    );
    assert_eq!(denied.status, 403);

    let (api, stub, token) = fixture(true);
    let sample = Prompt {
        question: vec!["Run tests?".into()],
        choices: vec![
            Choice {
                number: 1,
                label: "Yes".into(),
                detail: None,
                text: false,
            },
            Choice {
                number: 2,
                label: "No".into(),
                detail: Some("Explain".into()),
                text: false,
            },
        ],
        selected: 0,
    };
    *stub.prompt.lock().unwrap() = Some(sample.clone());

    let fetched = api.handle(
        &req(
            Method::Get,
            "/api/agents/pane-1/prompt",
            Some(&token),
            vec![],
        ),
        Instant::now(),
        1000,
    );
    assert_eq!(fetched.status, 200);
    let json: Value = serde_json::from_slice(&fetched.body).unwrap();
    assert_eq!(json["prompt"]["question"], json!(["Run tests?"]));

    let bad = api.handle(
        &req(
            Method::Post,
            "/api/agents/pane-1/prompt",
            Some(&token),
            br#"{"unexpected":true}"#.to_vec(),
        ),
        Instant::now(),
        1000,
    );
    assert_eq!(bad.status, 400);

    let answered = api.handle(
        &req(
            Method::Post,
            "/api/agents/pane-1/prompt",
            Some(&token),
            br#"{"question":["Run tests?"],"number":2,"label":"No"}"#.to_vec(),
        ),
        Instant::now(),
        1000,
    );
    assert_eq!(answered.status, 200);
    let (pane, choose) = stub.chosen.lock().unwrap().take().unwrap();
    assert_eq!(pane, "pane-1");
    assert_eq!(choose.number, 2);
    assert_eq!(choose.label, "No");
}
