//! `/api/control` relay checks for P4.G settings allow-list and pre-login
//! gating on `integrations install-skill`.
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
fn settings_relay_enforces_allow_list_and_prelogin() {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let stub = Arc::new(Stub::default());
    let settings = Settings {
        enabled: true,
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

    assert_eq!(send(&["config", "set", "colors.accent", "#3b82f6"]).0, 200);
    let refused = send(&["config", "set", "remote.enabled", "true"]);
    assert_eq!(refused.0, 403, "{refused:?}");
    assert_eq!(refused.1["error"], "credentials");

    let skill = send(&["integrations", "install-skill"]);
    assert_eq!(skill.0, 403, "{skill:?}");
    assert_eq!(skill.1["error"], "confirm_on_computer");

    #[cfg(target_os = "linux")]
    {
        login.set(crate::remote::headless::LoginState::WaitingForLogin);
        let waiting = send(&["integrations", "install-skill"]);
        assert_eq!(waiting.0, 503, "{waiting:?}");
        assert_eq!(waiting.1["error"], "waiting_for_login");
    }
}
