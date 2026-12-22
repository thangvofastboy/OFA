//! The phone's task actions (docs/plans/2026-12-22-task-actions.md): every
//! route behind the token and the terminal gate, bounded, and limits raised
//! only within the AGENTS.md exception of 2026-12-22.
use super::tasks::{Phone, task};
use crate::ledger::{Limits, NewTask, ReasonChange, Store, TaskLaunch, TaskState};
use crate::remote::{
    config::Settings,
    http::{Method, Response},
    tasks::{self, Error, Unasked},
};
use crate::tasks::Env;
use chrono::Utc;
use serde_json::{Value, json};
use std::{path::Path, sync::atomic::AtomicBool};

const PATHS: &[&str] = &[
    "/api/tasks/7/changes",
    "/api/tasks/7/limits",
    "/api/tasks/7/message",
    "/api/tasks/7/pause",
    "/api/tasks/7/resume",
    "/api/tasks/7/retry",
    "/api/tasks/7/tidy",
];

fn limits_body(max_running: u32, kinds: &[&str]) -> Value {
    json!({
        "max_running": max_running,
        "max_total": 12,
        "max_depth": 2,
        "allowed_kinds": kinds,
    })
}

fn edit_body(was: Value, new: Value) -> String {
    json!({ "was": was, "limits": new }).to_string()
}

/// A body each action route accepts.
fn body_for(path: &str) -> String {
    if path.ends_with("/message") {
        return json!({ "text": "Use the CSV module" }).to_string();
    }
    if path.ends_with("/limits") {
        return edit_body(limits_body(3, &["claude"]), limits_body(2, &["claude"]));
    }
    "{}".to_owned()
}

/// Every action route with both methods and the body it accepts.
fn every_action() -> Vec<(Method, &'static str, String)> {
    PATHS
        .iter()
        .flat_map(|path| [Method::Get, Method::Post].map(|method| (method, *path, body_for(path))))
        .collect()
}

fn answer(response: Response) -> (u16, Value) {
    let value = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
    (response.status, value)
}

#[test]
fn every_action_route_is_refused_with_the_terminal_off() {
    let phone = Phone::off();
    for (method, path, body) in every_action() {
        let (status, answer) = phone.send(method, path, Some(&body));
        assert_eq!(
            (status, &answer["error"]),
            (403, &json!("terminal_disabled")),
            "{method:?} {path}"
        );
    }
    assert!(phone.calls().is_empty(), "{:?}", phone.calls());
}

#[test]
fn with_the_terminal_on_no_action_route_is_refused_as_off() {
    for (method, path, body) in every_action() {
        let phone = Phone::on();
        let (_, answer) = phone.send(method, path, Some(&body));
        assert_ne!(
            answer["error"],
            json!("terminal_disabled"),
            "{method:?} {path}"
        );
    }
}

#[test]
fn without_a_token_no_action_route_answers() {
    // A missing token counts toward the lockout, so each route gets a
    // fresh server.
    for (method, path, body) in every_action() {
        let phone = Phone::on();
        let (status, _) = phone.send_with(method, path, Some(&body), None, &[]);
        assert_eq!(status, 401, "{method:?} {path}");
        assert!(phone.calls().is_empty());
    }
}

#[test]
fn a_set_secret_key_is_needed_on_every_action_route() {
    let settings = Settings::parse(
        "enabled = true\nallow_terminal = true\nterminal_secret = \"0123456789abcdef\"",
    )
    .unwrap();
    let phone = Phone::with(settings);
    for (method, path, body) in every_action() {
        let (status, answer) = phone.send(method, path, Some(&body));
        assert_eq!(
            (status, &answer["error"]),
            (403, &json!("terminal_secret")),
            "{method:?} {path}"
        );
    }
    assert!(phone.calls().is_empty());
}

#[test]
fn each_action_reaches_the_app_once_with_its_method() {
    let phone = Phone::on();
    let cases = [
        (Method::Get, "/api/tasks/7/changes", "tasks Changes(7)"),
        (Method::Post, "/api/tasks/7/limits", "tasks Limits { id: 7,"),
        (
            Method::Post,
            "/api/tasks/7/message",
            "tasks Message { id: 7, text: \"Use the CSV module\" }",
        ),
        (Method::Post, "/api/tasks/7/pause", "tasks Pause(7)"),
        (Method::Post, "/api/tasks/7/resume", "tasks Resume(7)"),
        (Method::Post, "/api/tasks/7/retry", "tasks Retry(7, None)"),
        (Method::Post, "/api/tasks/7/tidy", "tasks Tidy(7)"),
    ];
    for (method, path, call) in cases {
        let body = (method == Method::Post).then(|| body_for(path));
        let (status, answer) = phone.send(method, path, body.as_deref());
        assert_eq!(status, 200, "{path}: {answer}");
        let calls = phone.calls();
        let last = calls.last().unwrap();
        assert!(last.starts_with(call), "{last}");
    }
    assert_eq!(phone.calls().len(), cases.len());
}

#[test]
fn an_action_with_the_wrong_method_never_reaches_the_app() {
    let phone = Phone::on();
    for path in PATHS {
        let wrong = if path.ends_with("/changes") {
            Method::Post
        } else {
            Method::Get
        };
        let (status, answer) = phone.send(wrong, path, Some(&body_for(path)));
        assert_eq!(
            (status, &answer["error"]),
            (405, &json!("method")),
            "{path}"
        );
    }
    for path in ["/api/tasks/7/changes/x", "/api/tasks/7/tidyx"] {
        let (status, _) = phone.send(Method::Post, path, Some("{}"));
        assert_eq!(status, 404, "{path}");
    }
    assert!(phone.calls().is_empty(), "{:?}", phone.calls());
}

#[test]
fn a_message_is_one_to_4096_characters_of_text() {
    let phone = Phone::on();
    let path = "/api/tasks/7/message";
    for body in [
        json!({ "text": "x".repeat(4097) }),
        json!({ "text": "" }),
        json!({ "text": "   " }),
        json!({ "text": 5 }),
        json!({}),
    ] {
        let (status, answer) = phone.send(Method::Post, path, Some(&body.to_string()));
        assert_eq!((status, &answer["error"]), (400, &json!("bad_request")));
    }
    for body in ["[]", "not json"] {
        let (status, _) = phone.send(Method::Post, path, Some(body));
        assert_eq!(status, 400);
    }
    assert!(phone.calls().is_empty(), "{:?}", phone.calls());
    let full = json!({ "text": "x".repeat(4096) }).to_string();
    let (status, _) = phone.send(Method::Post, path, Some(&full));
    assert_eq!(status, 200);
}

#[test]
fn only_the_computer_adds_an_allowed_kind() {
    let phone = Phone::on();
    let added = edit_body(
        limits_body(3, &["claude"]),
        limits_body(3, &["claude", "codex"]),
    );
    let (status, answer) = phone.send(Method::Post, "/api/tasks/7/limits", Some(&added));
    assert_eq!(
        (status, &answer["error"]),
        (403, &json!("kinds_on_computer"))
    );
    // Dropping a kind, or naming one in another case, is no new kind.
    for (was, new) in [
        (&["claude", "codex"][..], &["claude"][..]),
        (&["claude"][..], &["Claude"][..]),
    ] {
        let body = edit_body(limits_body(3, was), limits_body(3, new));
        let (status, answer) = phone.send(Method::Post, "/api/tasks/7/limits", Some(&body));
        assert_eq!(status, 200, "{answer}");
    }
    assert_eq!(phone.calls().len(), 2);
}

#[test]
fn a_limits_edit_keeps_the_kinds_it_was_shown_and_checks_both_sides() {
    let phone = Phone::on();
    let body = edit_body(
        limits_body(3, &["codex", "claude"]),
        limits_body(2, &["codex", "claude"]),
    );
    let (status, _) = phone.send(Method::Post, "/api/tasks/7/limits", Some(&body));
    assert_eq!(status, 200);
    let calls = phone.calls();
    let call = calls.last().unwrap();
    // `was` compares with the ledger's row as stored; the new limits are
    // named canonically and listed once, as a new task's are.
    assert!(
        call.contains("was: Limits { max_running: 3, max_total: 12, max_depth: 2, allowed_kinds: [\"codex\", \"claude\"]"),
        "{call}"
    );
    assert!(
        call.contains("new: Limits { max_running: 2, max_total: 12, max_depth: 2, allowed_kinds: [\"claude\", \"codex\"]"),
        "{call}"
    );
    for body in [
        json!({ "limits": limits_body(2, &["claude"]) }).to_string(),
        json!({ "was": limits_body(2, &["claude"]) }).to_string(),
        edit_body(limits_body(0, &["claude"]), limits_body(2, &["claude"])),
        edit_body(limits_body(2, &["claude"]), limits_body(0, &["claude"])),
        edit_body(limits_body(2, &["nope"]), limits_body(2, &["claude"])),
    ] {
        let (status, answer) = phone.send(Method::Post, "/api/tasks/7/limits", Some(&body));
        assert_eq!((status, &answer["error"]), (400, &json!("bad_request")));
    }
    assert_eq!(phone.calls().len(), 1);
}

#[test]
fn the_new_refusals_have_their_own_codes() {
    let cases = [
        (Error::NoWorktree { id: 4 }, 404, "no_worktree"),
        (Error::NotRunning { id: 4 }, 409, "not_running"),
        (Error::OnHost { id: 4 }, 409, "on_host"),
        (Error::Unasked(Unasked::NoWindow), 409, "no_window"),
        (Error::Unasked(Unasked::WindowBusy), 409, "window_busy"),
        (
            Error::Engine(crate::tasks::Error::NotOpen { id: 4 }),
            409,
            "not_open",
        ),
        (
            Error::Engine(crate::tasks::Error::NotLaunched { id: 4 }),
            409,
            "refused",
        ),
        (
            Error::Engine(crate::tasks::Error::NotOwnAgent { id: 4 }),
            409,
            "not_own_agent",
        ),
        (
            Error::Engine(crate::tasks::Error::MessageTooLong { max: 4096 }),
            400,
            "bad_request",
        ),
    ];
    for (error, status, code) in cases {
        let label = format!("{error:?}");
        let (got, body) = answer(tasks::response(error));
        assert_eq!((got, &body["error"]), (status, &json!(code)), "{label}");
    }
}

/// `with_env` of the phone's route, without the user's config or hosts.
fn with_env<T>(ledger: &Path, run: impl FnOnce(&Env<'_>) -> T) -> T {
    let config = crate::config::Tasks::default();
    run(&Env {
        cancelled: &AtomicBool::new(false),
        config: &config,
        connect: &|_| None,
        guard: &|_, _| {},
        home: None,
        ledger,
        policy_home: None,
    })
}

fn limits(max_running: u32) -> Limits {
    Limits {
        max_running,
        max_total: 12,
        max_depth: 2,
        allowed_kinds: vec!["claude".into()],
        allowed_profiles: Vec::new(),
        budget_micro_usd: None,
    }
}

fn root(store: &mut Store, limits: &Limits) -> i64 {
    let task = NewTask {
        repo: "/tmp/ofa-test-repo/.git".into(),
        title: "Add CSV export".into(),
        prompt: "Add CSV export".into(),
        role: None,
        kind: "claude".into(),
        model: None,
        effort: None,
        profile: None,
        retry_of: None,
    };
    store.insert_root(&task, limits, None, Utc::now()).unwrap()
}

fn move_to(store: &mut Store, id: i64, to: TaskState) {
    assert!(
        store
            .transition(
                id,
                &[TaskState::Starting],
                to,
                ReasonChange::Keep,
                Utc::now()
            )
            .unwrap()
    );
}

#[test]
fn a_raise_needs_a_running_root_and_lowering_any_open_one() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = dir.path().join("ledger.sqlite3");
    let mut store = Store::open(&ledger).unwrap();
    let id = root(&mut store, &limits(3));

    // A starting root: a raise waits, a lowering applies.
    let refused =
        with_env(&ledger, |env| tasks::edit(env, id, &limits(3), &limits(4))).unwrap_err();
    assert!(matches!(refused, Error::NotRunning { .. }), "{refused:?}");
    let (status, body) = answer(tasks::response(refused));
    assert_eq!((status, &body["error"]), (409, &json!("not_running")));
    assert_eq!(store.limits(id).unwrap(), Some(limits(3)));
    with_env(&ledger, |env| tasks::edit(env, id, &limits(3), &limits(2))).unwrap();
    assert_eq!(store.limits(id).unwrap(), Some(limits(2)));

    move_to(&mut store, id, TaskState::Running);
    with_env(&ledger, |env| tasks::edit(env, id, &limits(2), &limits(5))).unwrap();
    assert_eq!(store.limits(id).unwrap(), Some(limits(5)));

    // The computer saved first: the phone's values are stale.
    let stale = with_env(&ledger, |env| tasks::edit(env, id, &limits(2), &limits(1))).unwrap_err();
    let (status, body) = answer(tasks::response(stale));
    assert_eq!((status, &body["error"]), (409, &json!("limits_changed")));
    assert_eq!(store.limits(id).unwrap(), Some(limits(5)));
}

#[test]
fn trees_carry_the_gauges_of_open_roots_only() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = dir.path().join("ledger.sqlite3");
    let mut store = Store::open(&ledger).unwrap();
    let open = root(&mut store, &limits(3));
    let ended = root(&mut store, &limits(4));
    move_to(&mut store, ended, TaskState::Cancelled);
    let roots = store.roots(30).unwrap();
    assert_eq!(roots.len(), 2);

    let trees = with_env(&ledger, |env| tasks::trees(env, &store, &roots)).unwrap();

    let trees = trees.as_object().unwrap();
    assert_eq!(
        trees.keys().collect::<Vec<_>>(),
        [&open.to_string()],
        "{trees:?}"
    );
    let tree = &trees[&open.to_string()];
    assert_eq!(tree["root"], open);
    assert_eq!(tree["paused"], false);
    assert_eq!(tree["limits"]["max_running"], 3);
    assert_eq!(tree["running"], 0);
    assert_eq!(tree["total"], 0);
    assert_eq!(tree["spend_micro_usd"], 0);
}

#[test]
fn a_rows_retried_flag_ignores_a_denied_rerun_and_only_roots_say_paused() {
    let root = task(1, None, TaskState::Running);
    let failed = task(2, Some(1), TaskState::Failed);
    let mut rerun = task(3, Some(1), TaskState::Running);
    rerun.retry_of = Some(2);
    let cancelled = task(4, Some(1), TaskState::Cancelled);
    let mut denied = task(5, Some(1), TaskState::Denied);
    denied.retry_of = Some(4);

    let rows = tasks::tree_rows(&[root, failed, rerun, cancelled, denied], true);

    let retried: Vec<(i64, bool)> = rows
        .iter()
        .map(|row| (row["id"].as_i64().unwrap(), row["retried"] == true))
        .collect();
    assert_eq!(
        retried,
        [(1, false), (2, true), (3, false), (4, false), (5, false)]
    );
    assert_eq!(rows[0]["paused"], true);
    assert!(rows[1..].iter().all(|row| row.get("paused").is_none()));
    assert_eq!(rows[2]["retry_of"], 2);
}

#[test]
fn changes_are_read_only_for_a_local_task_with_a_worktree() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = dir.path().join("ledger.sqlite3");
    let mut store = Store::open(&ledger).unwrap();
    let remote = root(&mut store, &limits(3));
    let launch = TaskLaunch {
        host: Some("someone@box".into()),
        worktree: Some(dir.path().to_string_lossy().into_owned()),
        ..TaskLaunch::default()
    };
    assert!(store.set_launch(remote, &launch, Utc::now()).unwrap());
    let bare = root(&mut store, &limits(3));
    let gone = root(&mut store, &limits(3));
    let launch = TaskLaunch {
        worktree: Some(dir.path().join("removed").to_string_lossy().into_owned()),
        ..TaskLaunch::default()
    };
    assert!(store.set_launch(gone, &launch, Utc::now()).unwrap());

    let refused = tasks::changes(&ledger, remote).unwrap_err();
    assert!(matches!(refused, Error::OnHost { .. }), "{refused:?}");
    for id in [bare, gone] {
        let refused = tasks::changes(&ledger, id).unwrap_err();
        assert!(matches!(refused, Error::NoWorktree { .. }), "{refused:?}");
    }
    let missing = tasks::changes(&ledger, 999).unwrap_err();
    assert_eq!(answer(tasks::response(missing)).0, 404);
}
