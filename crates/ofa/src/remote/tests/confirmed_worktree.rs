//! Remote confirm checks for `worktree remove ID` and `task tidy ID`:
//! refuses dirty worktrees, detects HEAD changes on redeem, and refuses
//! local CLI execution.
use super::api::{HOST, Stub, request};
use crate::{
    cli::{LaunchMode, LaunchOptions},
    control::Context,
    remote::{
        api::Api,
        config::Settings,
        confirmed::{Confirmed, Unconfirmable, worktree},
        devices::Store,
        http::Method,
        remote_confirm_consent,
    },
};
use serde_json::{Value, json};
use std::{path::Path, process::Command, sync::Arc, time::Instant};

const SECRET: &str = "terminal-secret-0123456789";

fn git(dir: &Path, args: &[&str]) {
    let status = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

#[test]
fn worktree_verification_refuses_dirty_tree_and_moved_head() {
    let dir = tempfile::tempdir().unwrap();
    git(dir.path(), &["init", "-b", "main"]);
    git(dir.path(), &["config", "user.email", "test@example.com"]);
    git(dir.path(), &["config", "user.name", "Test"]);
    std::fs::write(dir.path().join("a.txt"), "one\n").unwrap();
    git(dir.path(), &["add", "a.txt"]);
    git(dir.path(), &["commit", "-m", "init"]);

    let base = worktree::RemoveWorktreeTarget {
        boot_id: "b1".into(),
        cwd: dir.path().to_string_lossy().into_owned(),
        endpoint: 0,
        generation: 1,
        head: String::new(),
        label: "wt".into(),
        path: dir.path().to_owned(),
        window: gpui::WindowId::from(1u64),
        workspace_id: "ws-1".into(),
    };
    let resolved = worktree::complete_remove_worktree(base.clone()).unwrap();
    let Confirmed::RemoveWorktree(target) = resolved.target else {
        panic!("expected RemoveWorktree");
    };
    assert!(worktree::verify_remove_worktree(&target).is_ok());

    // Dirtying the tree causes resolve and verify to refuse.
    std::fs::write(dir.path().join("dirty.txt"), "x\n").unwrap();
    assert_eq!(
        worktree::complete_remove_worktree(base).unwrap_err(),
        Unconfirmable::DirtyWorktree
    );
    assert_eq!(
        worktree::verify_remove_worktree(&target).unwrap_err(),
        Unconfirmable::Changed
    );

    // Cleaning and moving HEAD also refuses verify.
    std::fs::remove_file(dir.path().join("dirty.txt")).unwrap();
    std::fs::write(dir.path().join("a.txt"), "two\n").unwrap();
    git(dir.path(), &["commit", "-am", "move"]);
    assert_eq!(
        worktree::verify_remove_worktree(&target).unwrap_err(),
        Unconfirmable::Changed
    );
}

#[test]
fn worktree_remove_and_task_tidy_use_tickets_and_refuse_local_cli() {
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
    let paired = api.handle(
        &request(
            Method::Post,
            "/api/pair",
            HOST,
            None,
            Some(&json!({ "code": code.digits, "name": "Phone" }).to_string()),
        ),
        now,
        1_700_000_000,
    );
    let token = serde_json::from_slice::<Value>(&paired.body).unwrap()["token"]
        .as_str()
        .unwrap()
        .to_owned();

    for args in [
        &["worktree", "remove", "ws-wt"][..],
        &["task", "tidy", "5"][..],
    ] {
        let mut ask = request(
            Method::Post,
            "/api/control",
            HOST,
            Some(&token),
            Some(&json!({ "args": args }).to_string()),
        );
        ask.headers
            .push(("x-ofa-terminal-secret".to_owned(), SECRET.to_owned()));
        let resp = api.handle(&ask, now, 1_700_000_000);
        assert_eq!(resp.status, 428, "{args:?}");
        let ticket = serde_json::from_slice::<Value>(&resp.body).unwrap()["ticket"]
            .as_str()
            .unwrap()
            .to_owned();

        let mut redeem = request(
            Method::Post,
            "/api/control",
            HOST,
            Some(&token),
            Some(&json!({ "args": args, "ticket": ticket }).to_string()),
        );
        redeem
            .headers
            .push(("x-ofa-terminal-secret".to_owned(), SECRET.to_owned()));
        let done = api.handle(&redeem, now, 1_700_000_000);
        assert_eq!(done.status, 202, "{args:?}");

        let LaunchMode::Control(inv) = LaunchOptions::parse(args.iter().copied()).unwrap().mode
        else {
            panic!("expected control mode");
        };
        assert!(matches!(
            crate::control::dispatch(inv.command, &Context::new(true, None)),
            Err(crate::Error::ControlRejected { .. })
        ));
    }
    assert_eq!(stub.confirmed.lock().unwrap().len(), 2);
}
