//! Changing `LoginState` or turning off remote-confirm consent invalidates
//! open remote-confirm tickets so they can never be redeemed afterwards.
use super::api::{HOST, Stub, request};
use crate::remote::{
    api::Api,
    config::Settings,
    devices::Store,
    headless::{Login, LoginState},
    http::Method,
    remote_confirm_consent,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};

const SECRET: &str = "terminal-secret-0123456789";

fn settings() -> Settings {
    let text = format!("terminal_secret = \"{SECRET}\"");
    Settings {
        allow_remote_confirm: true,
        enabled: true,
        terminal_secret: toml::from_str::<Settings>(&text).unwrap().terminal_secret,
        ..Settings::default()
    }
}

fn setup() -> (Api, Arc<Stub>, Login, String, tempfile::TempDir, Instant) {
    let dir = tempfile::tempdir().unwrap();
    remote_confirm_consent::set_confirmed(dir.path(), true).unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let stub = Arc::new(Stub::default());
    let login = Login::fixed(LoginState::LoggedIn);
    let api = Api::new(settings(), store.clone(), stub.clone()).waiting_on(Some(login.clone()));
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let body = json!({ "code": code.digits, "name": "Phone" }).to_string();
    let paired = api.handle(
        &request(Method::Post, "/api/pair", HOST, None, Some(&body)),
        now,
        1_700_000_000,
    );
    let paired: Value = serde_json::from_slice(&paired.body).unwrap();
    let token = paired["token"].as_str().unwrap().to_owned();
    (api, stub, login, token, dir, now)
}

fn quit(api: &Api, token: &str, ticket: Option<&str>, now: Instant) -> (u16, Value) {
    let mut body = json!({ "args": ["app", "quit"] });
    if let Some(ticket) = ticket {
        body["ticket"] = json!(ticket);
    }
    let mut req = request(
        Method::Post,
        "/api/control",
        HOST,
        Some(token),
        Some(&body.to_string()),
    );
    req.headers
        .push(("x-ofa-terminal-secret".to_owned(), SECRET.to_owned()));
    let response = api.handle(&req, now, 1_700_000_000);
    let parsed = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
    (response.status, parsed)
}

#[test]
fn login_state_transition_invalidates_open_confirm_tickets() {
    let (api, stub, login, token, _dir, now) = setup();
    let asked = quit(&api, &token, None, now);
    assert_eq!(asked.0, 428);
    let ticket = asked.1["ticket"].as_str().unwrap().to_owned();

    login.set(LoginState::WaitingForLogin);
    login.set(LoginState::LoggedIn);

    let redeemed = quit(&api, &token, Some(&ticket), now);
    assert_eq!(redeemed.0, 409);
    assert_eq!(redeemed.1["error"], "ticket_expired");
    assert_eq!(redeemed.1["ran"], false);
    assert!(stub.confirmed.lock().unwrap().is_empty());
}

#[test]
fn toggling_consent_off_and_on_invalidates_open_confirm_tickets() {
    let (api, stub, _login, token, dir, now) = setup();
    let asked = quit(&api, &token, None, now);
    assert_eq!(asked.0, 428);
    let ticket = asked.1["ticket"].as_str().unwrap().to_owned();

    remote_confirm_consent::set_confirmed(dir.path(), false).unwrap();
    let while_off = quit(&api, &token, Some(&ticket), now);
    assert_eq!(while_off.0, 403);
    assert_eq!(while_off.1["error"], "confirm_on_computer");

    remote_confirm_consent::set_confirmed(dir.path(), true).unwrap();
    let after_on = quit(&api, &token, Some(&ticket), now);
    assert_eq!(after_on.0, 409);
    assert_eq!(after_on.1["error"], "ticket_expired");
    assert_eq!(after_on.1["ran"], false);
    assert!(stub.confirmed.lock().unwrap().is_empty());
}
