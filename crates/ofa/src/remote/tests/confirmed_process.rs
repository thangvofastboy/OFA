//! Remote-confirmed process termination: `processes kill PID --pane ID`
//! requires a single-use ticket, verifies PID + start time and pane subtree
//! ancestry, refuses the root/OFA process, and sends `SIGTERM` to that exact
//! PID only.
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
fn processes_kill_requires_pane_and_uses_remote_confirm_ticket() {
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

    let missing_pane = send(json!({ "args": ["processes", "kill", "123"] }));
    assert_eq!(missing_pane.0, 403, "{missing_pane:?}");
    assert_eq!(missing_pane.1["error"], "needs_pane");

    let args = ["processes", "kill", "123", "--pane", "w_1:p1"];
    let ask = send(json!({ "args": args }));
    assert_eq!(ask.0, 428, "{ask:?}");
    assert_eq!(ask.1["error"], "confirm_required");
    let ticket = ask.1["ticket"].as_str().unwrap().to_owned();

    let redeem = send(json!({ "args": args, "ticket": ticket }));
    assert_eq!(redeem.0, 202, "{redeem:?}");
    assert_eq!(redeem.1["ran"], true);
    assert_eq!(stub.confirmed.lock().unwrap().len(), 1);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn kill_verifies_identity_and_signals_real_child() {
    use crate::remote::confirmed::{Confirmed, Unconfirmable, process as confirmed_process};
    use std::{os::unix::process::ExitStatusExt, process::Command};

    let root_pid = std::process::id();
    assert_eq!(
        confirmed_process::resolve_under_root("p1", root_pid, root_pid).unwrap_err(),
        Unconfirmable::ProtectedProcess
    );

    let mut child = Command::new("sleep").arg("60").spawn().unwrap();
    let child_pid = child.id();

    let result = (|| {
        let resolved = confirmed_process::resolve_under_root("p1", root_pid, child_pid).unwrap();
        assert!(resolved.text.contains(&child_pid.to_string()));
        let Confirmed::KillProcess(target) = resolved.target else {
            panic!("expected KillProcess target");
        };

        let mut tampered = target.clone();
        tampered.victim.started = tampered.victim.started.wrapping_add(1);
        assert_eq!(
            confirmed_process::run(&tampered, "Phone"),
            Err(Unconfirmable::Changed)
        );
        assert!(child.try_wait().unwrap().is_none());

        assert_eq!(confirmed_process::run(&target, "Phone"), Ok(()));
        child.wait().unwrap()
    })();

    if result.signal() != Some(15) {
        let _ = child.kill();
        let _ = child.wait();
    }
    assert_eq!(result.signal(), Some(15));
}
