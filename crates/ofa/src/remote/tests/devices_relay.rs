//! Relay matrix for host, ports, processes, cleanup, devices and teleport:
//! verifies normal classification and pre-login gating (`waiting_for_login`).
use super::api::{HOST, Stub, request};
use crate::remote::{
    api::Api,
    config::Settings,
    devices::Store,
    http::{Method, Response},
    remote_confirm_consent,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};

const SECRET: &str = "terminal-secret-0123456789";

#[test]
fn devices_family_relay_classes_and_prelogin() {
    let dir = tempfile::tempdir().unwrap();
    remote_confirm_consent::set_confirmed(dir.path(), true).unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let stub = Arc::new(Stub::default());
    let text = format!("terminal_secret = \"{SECRET}\"");
    let settings = Settings {
        allow_remote_confirm: true,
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

    let send = |args: &[&str]| -> (u16, Value) {
        let payload = json!({ "args": args }).to_string();
        let mut req = request(
            Method::Post,
            "/api/control",
            HOST,
            Some(token),
            Some(&payload),
        );
        req.headers
            .push(("x-ofa-terminal-secret".to_owned(), SECRET.to_owned()));
        let resp: Response = api.handle(&req, now, 1_700_000_000);
        (
            resp.status,
            serde_json::from_slice(&resp.body).unwrap_or(Value::Null),
        )
    };

    for args in [
        &["host", "list"][..],
        &["ports", "list"][..],
        &["system"][..],
        &["usage"][..],
        &["cleanup", "status"][..],
        &["cleanup", "auto"][..],
        &["cleanup", "junk"][..],
        &["processes", "--pane", "w_1:p1"][..],
    ] {
        assert_eq!(send(args).0, 200, "read {args:?}");
    }

    for args in [
        &["host", "select", "local"][..],
        &["ports", "unforward", "3000"][..],
        &["ports", "open", "3000"][..],
        &["devices"][..],
        &["cleanup", "open"][..],
    ] {
        assert_eq!(send(args).0, 200, "act {args:?}");
    }

    for args in [
        &["ports", "forward", "3000"][..],
        &["teleport", "--to", "box"][..],
    ] {
        let answer = send(args);
        assert_eq!(answer.0, 403, "confirm_on_computer {args:?}: {answer:?}");
        assert_eq!(answer.1["error"], "confirm_on_computer");
    }

    let needs_pane = send(&["processes"]);
    assert_eq!(needs_pane.0, 403, "{needs_pane:?}");
    assert_eq!(needs_pane.1["error"], "needs_pane");

    // Before login, reads keep answering while confirms wait for login.
    #[cfg(target_os = "linux")]
    {
        login.set(crate::remote::headless::LoginState::WaitingForLogin);
        for args in [
            &["ports", "forward", "3000"][..],
            &["teleport", "--to", "box"][..],
            &["processes", "kill", "123", "--pane", "p1"][..],
        ] {
            let answer = send(args);
            assert_eq!(answer.0, 503, "prelogin {args:?}: {answer:?}");
            assert_eq!(answer.1["error"], "waiting_for_login");
        }
        for args in [
            &["host", "list"][..],
            &["ports", "list"][..],
            &["system"][..],
        ] {
            assert_eq!(send(args).0, 200, "prelogin read {args:?}");
        }
    }
}
