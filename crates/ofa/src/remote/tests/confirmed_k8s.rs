//! Remote-confirmed Kubernetes and Argo CD mutations: ticket flow over
//! `/api/control`, pre-login gating, and snapshot drift verification.
use super::api::{HOST, Stub, request};
use crate::remote::{
    api::Api,
    config::Settings,
    confirmed::{Unconfirmable, k8s},
    devices::Store,
    http::{Method, Response},
    remote_confirm_consent,
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};

const SECRET: &str = "terminal-secret-0123456789";

#[test]
fn k8s_and_argocd_mutations_use_remote_confirm_and_wait_before_login() {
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
    let api = Api::new(settings, store.clone(), stub.clone());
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

    let send = |payload: Value| -> (u16, Value) {
        let mut req = request(
            Method::Post,
            "/api/control",
            HOST,
            Some(token),
            Some(&payload.to_string()),
        );
        req.headers
            .push(("x-ofa-terminal-secret".to_owned(), SECRET.to_owned()));
        let resp: Response = api.handle(&req, now, 1_700_000_000);
        (
            resp.status,
            serde_json::from_slice(&resp.body).unwrap_or(Value::Null),
        )
    };

    let cases: &[&[&str]] = &[
        &[
            "k8s",
            "scale",
            "--context",
            "prod",
            "--namespace",
            "app",
            "--deployment",
            "web",
            "--replicas",
            "4",
        ],
        &[
            "k8s",
            "restart",
            "--context",
            "prod",
            "--namespace",
            "app",
            "--deployment",
            "web",
        ],
        &["argocd", "sync", "web-prod"],
        &["argocd", "rollback", "web-prod", "--revision", "7"],
    ];

    for args in cases {
        let ask = send(json!({ "args": args }));
        assert_eq!(ask.0, 428, "{args:?}: {ask:?}");
        assert_eq!(ask.1["error"], "confirm_required");
        let ticket = ask.1["ticket"].as_str().unwrap().to_owned();
        let redeem = send(json!({ "args": args, "ticket": ticket }));
        assert_eq!(redeem.0, 202, "{args:?}: {redeem:?}");
        assert_eq!(redeem.1["ran"], true);
    }
    assert_eq!(stub.confirmed.lock().unwrap().len(), cases.len());

    #[cfg(target_os = "linux")]
    {
        login.set(crate::remote::headless::LoginState::WaitingForLogin);
        let waiting = send(json!({ "args": ["argocd", "sync", "web-prod"] }));
        assert_eq!(waiting.0, 503, "{waiting:?}");
        assert_eq!(waiting.1["error"], "waiting_for_login");
    }
}

#[test]
fn verifies_generation_and_revision_drift() {
    assert_eq!(k8s::verify_generation(3, 3), Ok(()));
    assert_eq!(k8s::verify_generation(3, 4), Err(Unconfirmable::Changed));
    assert_eq!(k8s::verify_revision(Some("rev1"), Some("rev1")), Ok(()));
    assert_eq!(
        k8s::verify_revision(Some("rev1"), Some("rev2")),
        Err(Unconfirmable::Changed)
    );
    assert_eq!(
        k8s::verify_revision(Some("rev1"), None),
        Err(Unconfirmable::Changed)
    );
}
