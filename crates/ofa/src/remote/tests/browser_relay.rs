//! `/api/control` relay checks for `browser` commands: inline screenshot
//! (`browser screenshot TAB`) is allowed as `Read`; writing a `PATH` stays
//! refused with `writes_path`.
use super::api::{HOST, Stub, request};
use crate::remote::{
    api::Api,
    config::Settings,
    devices::Store,
    http::{Method, Response},
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};

#[test]
fn browser_relay_allows_inline_screenshot_and_refuses_path() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let stub = Arc::new(Stub::default());
    let settings = Settings {
        enabled: true,
        ..Settings::default()
    };
    let api = Api::new(settings, store.clone(), stub);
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

    let send = |args: &[&str]| -> (u16, Value) {
        let payload = json!({ "args": args }).to_string();
        let req = request(
            Method::Post,
            "/api/control",
            HOST,
            Some(token),
            Some(&payload),
        );
        let resp: Response = api.handle(&req, now, 1_700_000_000);
        (
            resp.status,
            serde_json::from_slice(&resp.body).unwrap_or(Value::Null),
        )
    };

    for args in [
        &["browser", "list"][..],
        &["browser", "navigate", "3", "https://example.com"][..],
        &["browser", "back", "3"][..],
        &["browser", "text", "3"][..],
        &["browser", "close", "3"][..],
        &["browser", "screenshot", "3"][..],
    ] {
        assert_eq!(send(args).0, 200, "{args:?}");
    }

    let refused = send(&["browser", "screenshot", "3", "/tmp/page.png"]);
    assert_eq!(refused.0, 403, "{refused:?}");
    assert_eq!(refused.1["error"], "writes_path");
}
