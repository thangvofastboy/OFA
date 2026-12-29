//! `/api/control` checks for P4.K: `logs` requires the terminal + secret gate,
//! `logs --path` is refused (`credentials`), `update install` confirms on the
//! computer (and waits before login), and `diagnostics bundle` is refused.
use super::api::{HOST, Stub, request};
use crate::remote::{
    api::Api,
    config::Settings,
    devices::Store,
    http::{Method, Response},
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};

const SECRET: &str = "terminal-secret-0123456789";

#[test]
fn app_relay_gates_logs_updates_and_diagnostics() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let stub = Arc::new(Stub::default());
    let text = format!("terminal_secret = \"{SECRET}\"");
    let settings = Settings {
        allow_terminal: true,
        enabled: true,
        terminal_secret: toml::from_str::<Settings>(&text).unwrap().terminal_secret,
        ..Settings::default()
    };
    let api = Api::new(settings, store.clone(), stub);
    #[cfg(target_os = "linux")]
    let login =
        crate::remote::headless::Login::fixed(crate::remote::headless::LoginState::LoggedIn);
    #[cfg(target_os = "linux")]
    let api = api.waiting_on(Some(login.clone()));
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let body = json!({ "code": code.digits, "name": "Phone" }).to_string();
    let paired = api.handle(
        &request(Method::Post, "/api/pair", HOST, None, Some(&body)),
        now,
        1_700_000_000,
    );
    let paired: Value = serde_json::from_slice(&paired.body).unwrap();
    let token = paired["token"].as_str().unwrap();

    let send = |args: &[&str], with_secret: bool| -> (u16, Value) {
        let payload = json!({ "args": args }).to_string();
        let mut req = request(
            Method::Post,
            "/api/control",
            HOST,
            Some(token),
            Some(&payload),
        );
        if with_secret {
            req.headers
                .push(("x-ofa-terminal-secret".to_owned(), SECRET.to_owned()));
        }
        let resp: Response = api.handle(&req, now, 1_700_000_000);
        (
            resp.status,
            serde_json::from_slice(&resp.body).unwrap_or(Value::Null),
        )
    };

    // Logs require the terminal secret gate.
    assert_eq!(send(&["logs", "--lines", "20"], false).0, 403);
    assert_eq!(send(&["logs", "--lines", "20"], true).0, 200);

    let path_refused = send(&["logs", "--path"], true);
    assert_eq!(path_refused.0, 403, "{path_refused:?}");
    assert_eq!(path_refused.1["error"], "credentials");

    let diag = send(&["diagnostics", "bundle", "/tmp/x.txt"], true);
    assert_eq!(diag.0, 403, "{diag:?}");
    assert_eq!(diag.1["error"], "writes_path");

    let install = send(&["update", "install"], true);
    assert_eq!(install.0, 403, "{install:?}");
    assert_eq!(install.1["error"], "confirm_on_computer");

    #[cfg(target_os = "linux")]
    {
        login.set(crate::remote::headless::LoginState::WaitingForLogin);
        let waiting = send(&["update", "install"], true);
        assert_eq!(waiting.0, 503, "{waiting:?}");
        assert_eq!(waiting.1["error"], "waiting_for_login");
    }
}
