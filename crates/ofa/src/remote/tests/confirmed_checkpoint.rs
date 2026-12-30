//! `checkpoint restore ID` as a remote confirm: restoring verifies the
//! checkout and `HEAD` before rolling files back, and `/api/control` follows
//! the full ticket lifecycle. (Socket rejection of `ticket`/`confirmed` fields
//! on `WorkOp::Restore` lives in `control::server::tests::no_confirmed_field`.)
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

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn checkpoint_restore_resolves_restores_and_refuses_changed_head() {
    use crate::checkpoint::{self, direct};
    use crate::remote::confirmed::{Confirmed, Unconfirmable, checkpoint as confirmed_cp};
    use std::process::Command;

    fn git(dir: &std::path::Path, args: &[&str]) {
        let status = Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?} failed");
    }

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git(root, &["init", "-b", "main"]);
    std::fs::write(root.join("file.txt"), "v1\n").unwrap();
    git(root, &["add", "file.txt"]);
    git(root, &["commit", "-m", "initial"]);

    let checkout = checkpoint::local::checkout(root).unwrap();
    std::fs::write(root.join("file.txt"), "v2\n").unwrap();
    let Some(id) = direct::create(&checkout, "before v3", direct::here).unwrap() else {
        panic!("expected checkpoint id");
    };
    std::fs::write(root.join("file.txt"), "v3\n").unwrap();

    let resolved = confirmed_cp::resolve_path(root, &id).unwrap();
    assert!(resolved.text.contains(&id));
    assert!(resolved.text.contains("before v3"));
    assert!(resolved.text.contains("main"));
    let Confirmed::RestoreCheckpoint(target) = resolved.target else {
        panic!("expected RestoreCheckpoint target");
    };
    assert_eq!(confirmed_cp::run(&target, "Phone"), Ok(()));
    assert_eq!(
        std::fs::read_to_string(root.join("file.txt")).unwrap(),
        "v2\n"
    );

    // Changing HEAD invalidates the resolved target and leaves files untouched.
    let stale = confirmed_cp::resolve_path(root, &id).unwrap();
    let Confirmed::RestoreCheckpoint(stale_target) = stale.target else {
        panic!("expected RestoreCheckpoint target");
    };
    std::fs::write(root.join("file.txt"), "v4\n").unwrap();
    git(root, &["add", "file.txt"]);
    git(root, &["commit", "-m", "advance head"]);
    assert_eq!(
        confirmed_cp::run(&stale_target, "Phone"),
        Err(Unconfirmable::Changed)
    );
    assert_eq!(
        std::fs::read_to_string(root.join("file.txt")).unwrap(),
        "v4\n"
    );

    assert!(matches!(
        confirmed_cp::resolve_path(root, "9999999999999999"),
        Err(Unconfirmable::MissingCheckpoint)
    ));
}

#[test]
fn checkpoint_restore_ticket_flow_over_control_api() {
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

    // Without an ID, it falls back to computer confirm.
    let no_id = send(json!({ "args": ["checkpoint", "restore"] }));
    assert_eq!(no_id.0, 403);
    assert_eq!(no_id.1["error"], "confirm_on_computer");

    // Ask -> 428 confirm_required with ticket.
    let ask = send(json!({ "args": ["checkpoint", "restore", "0001700000000000"] }));
    assert_eq!(ask.0, 428, "{ask:?}");
    assert_eq!(ask.1["error"], "confirm_required");
    let ticket = ask.1["ticket"].as_str().unwrap().to_owned();

    // Redeem -> 202 started.
    let redeem = send(json!({
        "args": ["checkpoint", "restore", "0001700000000000"],
        "ticket": ticket,
    }));
    assert_eq!(redeem.0, 202, "{redeem:?}");
    assert_eq!(redeem.1["ran"], true);
    assert_eq!(stub.confirmed.lock().unwrap().as_slice(), &["Phone"]);

    // Replay -> 409 ticket_expired.
    let replay = send(json!({
        "args": ["checkpoint", "restore", "0001700000000000"],
        "ticket": ticket,
    }));
    assert_eq!(replay.0, 409);
    assert_eq!(replay.1["error"], "ticket_expired");
    assert_eq!(replay.1["ran"], false);

    // Target changed -> 409 target_changed, ran:false.
    let ask2 = send(json!({ "args": ["checkpoint", "restore", "0001700000000000"] }));
    let ticket2 = ask2.1["ticket"].as_str().unwrap().to_owned();
    *stub.confirm_next.lock().unwrap() =
        Some(Err(crate::remote::confirmed::Unconfirmable::Changed));
    let changed = send(json!({
        "args": ["checkpoint", "restore", "0001700000000000"],
        "ticket": ticket2,
    }));
    assert_eq!(changed.0, 409);
    assert_eq!(changed.1["error"], "target_changed");
    assert_eq!(changed.1["ran"], false);
}
