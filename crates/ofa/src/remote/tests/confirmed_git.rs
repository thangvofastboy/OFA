//! Outward Git and PR actions as remote confirms: `git push`, `pr create`,
//! `pr comment`, `pr review`, and `pr queue` require a ticket and run only
//! against the verified SHA/head; `git commit` runs hooks, so it passes the
//! terminal gate.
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
fn git_commit_needs_the_terminal_gate_and_outward_actions_require_remote_confirm() {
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

    // Commit runs the checkout's hooks: terminal control is off here.
    let commit = send(json!({ "args": ["git", "commit", "feat: ok"] }));
    assert_eq!(
        (commit.0, commit.1["error"].as_str()),
        (403, Some("terminal_disabled")),
        "{commit:?}"
    );
    assert!(stub.controls.lock().unwrap().is_empty());

    // Each outward action requires a single-use ticket and verifies on redeem.
    let cases: &[&[&str]] = &[
        &["git", "push"],
        &["pr", "create", "--title", "Add feature"],
        &["pr", "comment", "Looks good"],
        &["pr", "review", "approve", "--body", "Ship it"],
        &["pr", "queue"],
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
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn push_refuses_when_head_moved_since_ticket() {
    use crate::pull_request::Input;
    use crate::remote::confirmed::{Confirmed, Unconfirmable, git as confirmed_git};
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
    git(root, &["init", "-b", "feat/x"]);
    std::fs::write(root.join("a.txt"), "1\n").unwrap();
    git(root, &["add", "a.txt"]);
    git(root, &["commit", "-m", "first"]);

    let input = Input {
        repo_key: Some(root.join(".git").to_string_lossy().into_owned()),
        checkout: Some(root.to_string_lossy().into_owned()),
        branch: "feat/x".to_owned(),
    };
    let resolved = confirmed_git::resolve_push(&input).unwrap();
    assert!(resolved.text.contains("feat/x"));
    let Confirmed::Push(target) = resolved.target else {
        panic!("expected Push target");
    };

    // Move HEAD: confirmed push must refuse without touching origin.
    std::fs::write(root.join("a.txt"), "2\n").unwrap();
    git(root, &["add", "a.txt"]);
    git(root, &["commit", "-m", "second"]);
    assert_eq!(
        confirmed_git::run_push(&target, "Phone"),
        Err(Unconfirmable::Changed)
    );
}
