//! Remote confirm ticket flow for `window close [ID]` and `workspace close ID`,
//! plus refusal on the local CLI path.
use super::api::{HOST, Stub, request};
use crate::{
    cli::{LaunchMode, LaunchOptions},
    control::{Action, Class, Context, classify},
    remote::{
        api::Api,
        config::Settings,
        devices::Store,
        http::Method,
        remote_confirm_consent,
    },
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};

const SECRET: &str = "terminal-secret-0123456789";

fn setup() -> (Api, Arc<Stub>, String, tempfile::TempDir, Instant) {
    let dir = tempfile::tempdir().unwrap();
    remote_confirm_consent::set_confirmed(dir.path(), true).unwrap();
    let text = format!("terminal_secret = \"{SECRET}\"");
    let settings = Settings {
        allow_remote_confirm: true,
        enabled: true,
        terminal_secret: toml::from_str::<Settings>(&text).unwrap().terminal_secret,
        ..Settings::default()
    };
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let stub = Arc::new(Stub::default());
    let api = Api::new(settings, store.clone(), stub.clone());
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
    (api, stub, token, dir, now)
}

fn call(api: &Api, token: &str, args: &[&str], ticket: Option<&str>, now: Instant) -> (u16, Value) {
    let mut body = json!({ "args": args });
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
fn window_and_workspace_close_require_tickets_and_refuse_local_cli() {
    let (api, stub, token, _dir, now) = setup();

    for args in [
        &["window", "close", "7"][..],
        &["workspace", "close", "ws-1"][..],
    ] {
        let asked = call(&api, &token, args, None, now);
        assert_eq!(asked.0, 428, "{args:?}");
        let ticket = asked.1["ticket"].as_str().unwrap().to_owned();
        let done = call(&api, &token, args, Some(&ticket), now);
        assert_eq!(done.0, 202, "{args:?}");
        assert_eq!(done.1["ran"], true);
    }
    assert_eq!(stub.confirmed.lock().unwrap().len(), 2);

    // Local CLI refuses both without touching the socket.
    for args in [
        &["window", "close", "7"][..],
        &["workspace", "close", "ws-1"][..],
    ] {
        let LaunchMode::Control(inv) = LaunchOptions::parse(args.iter().copied()).unwrap().mode
        else {
            panic!("expected control mode");
        };
        assert!(matches!(
            crate::control::dispatch(inv.command, &Context::new(true, None)),
            Err(crate::Error::ControlRejected { .. })
        ));
    }

    let LaunchMode::Control(inv) = LaunchOptions::parse(["workspace", "close", "ws-1"]).unwrap().mode
    else {
        panic!("expected control mode");
    };
    assert_eq!(
        classify(&inv.command),
        Class::RemoteConfirm(Action::CloseWorkspace { id: "ws-1".into() })
    );
}
