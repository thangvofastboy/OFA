//! The phone's Claude profile fields (docs/plans/2026-12-22-task-profiles.md):
//! every route behind the token and the terminal gate, names bounded, an
//! older app's limits edit keeping the stored list, and no email anywhere.
use super::tasks::{Phone, start_body, task};
use crate::ledger::{Limits, NewTask, ReasonChange, Store, TaskState};
use crate::remote::{
    http::Method,
    tasks::{self, Error, Omitted},
};
use crate::tasks::Env;
use chrono::Utc;
use serde_json::{Value, json};
use std::{path::Path, sync::atomic::AtomicBool};

fn limits_body(max_running: u32, profiles: Option<&[&str]>) -> Value {
    let mut body = json!({
        "max_running": max_running,
        "max_total": 12,
        "max_depth": 2,
        "allowed_kinds": ["claude"],
    });
    if let Some(profiles) = profiles {
        body["allowed_profiles"] = json!(profiles);
    }
    body
}

fn edit_body(was: Value, new: Value) -> String {
    json!({ "was": was, "limits": new }).to_string()
}

/// Each profile route with a body it accepts.
fn routes() -> Vec<(&'static str, String)> {
    let mut start = start_body();
    start["profile"] = json!("work");
    start["limits"]["allowed_profiles"] = json!(["work", "alt"]);
    let profiles = Some(&["work"][..]);
    vec![
        ("/api/tasks", start.to_string()),
        (
            "/api/tasks/7/approve",
            json!({ "profile": "auto" }).to_string(),
        ),
        (
            "/api/tasks/7/retry",
            json!({ "profile": "alt" }).to_string(),
        ),
        (
            "/api/tasks/7/profile",
            json!({ "profile": "alt" }).to_string(),
        ),
        (
            "/api/tasks/7/limits",
            edit_body(limits_body(3, profiles), limits_body(2, profiles)),
        ),
    ]
}

#[test]
fn every_profile_route_is_refused_with_the_terminal_off() {
    let phone = Phone::off();
    for (path, body) in routes() {
        for method in [Method::Get, Method::Post] {
            let (status, answer) = phone.send(method, path, Some(&body));
            assert_eq!(
                (status, &answer["error"]),
                (403, &json!("terminal_disabled")),
                "{method:?} {path}"
            );
        }
    }
    assert!(phone.calls().is_empty(), "{:?}", phone.calls());
}

#[test]
fn without_a_token_no_profile_route_answers() {
    // A missing token counts toward the lockout: a fresh server each.
    for (path, body) in routes() {
        let phone = Phone::on();
        let (status, _) = phone.send_with(Method::Post, path, Some(&body), None, &[]);
        assert_eq!(status, 401, "{path}");
        assert!(phone.calls().is_empty());
    }
}

#[test]
fn with_the_terminal_on_each_profile_route_reaches_the_app_with_its_pick() {
    let expected = [
        "tasks Start(",
        "tasks Approve(7, Some(Auto))",
        "tasks Retry(7, Some(Named(\"alt\")))",
        "tasks Profile(7, Named(\"alt\"))",
        "tasks Limits { id: 7,",
    ];
    for ((path, body), call) in routes().into_iter().zip(expected) {
        let phone = Phone::on();
        let (status, answer) = phone.send(Method::Post, path, Some(&body));
        assert_eq!(status, 200, "{path}: {answer}");
        let calls = phone.calls();
        assert_eq!(calls.len(), 1, "{calls:?}");
        assert!(calls[0].starts_with(call), "{}", calls[0]);
    }
}

#[test]
fn a_new_task_carries_its_profile_and_a_sorted_list() {
    let phone = Phone::on();
    let mut body = start_body();
    body["profile"] = json!("work");
    body["limits"]["allowed_profiles"] = json!(["work", "alt", "work"]);
    let (status, answer) = phone.send(Method::Post, "/api/tasks", Some(&body.to_string()));
    assert_eq!(status, 200, "{answer}");
    let call = phone.calls().pop().unwrap();
    assert!(
        call.contains("allowed_profiles: [\"alt\", \"work\"]"),
        "{call}"
    );
    assert!(call.contains("profile: Some(Named(\"work\"))"), "{call}");

    // No profile and no list: picked for it, any enabled one allowed.
    let (status, _) = phone.send(Method::Post, "/api/tasks", Some(&start_body().to_string()));
    assert_eq!(status, 200);
    let call = phone.calls().pop().unwrap();
    assert!(call.contains("allowed_profiles: []"), "{call}");
    assert!(call.contains("profile: None"), "{call}");
}

#[test]
fn profile_names_are_bounded_before_the_app_sees_them() {
    let phone = Phone::on();
    let many: Vec<String> = (0..65).map(|index| format!("p{index}")).collect();
    let long = "a".repeat(65);
    let mut bodies = Vec::new();
    for list in [
        json!(many),
        json!(["../x"]),
        json!(["-x"]),
        json!([long]),
        json!([5]),
        json!("work"),
    ] {
        let mut body = start_body();
        body["limits"]["allowed_profiles"] = list;
        bodies.push(("/api/tasks", body.to_string()));
    }
    for profile in [json!("../x"), json!(""), json!(5), json!(["work"])] {
        let mut body = start_body();
        body["profile"] = profile.clone();
        bodies.push(("/api/tasks", body.to_string()));
        let body = json!({ "profile": profile }).to_string();
        bodies.push(("/api/tasks/7/approve", body.clone()));
        bodies.push(("/api/tasks/7/retry", body.clone()));
        bodies.push(("/api/tasks/7/profile", body));
    }
    // The switch names its profile; a broken body is refused, not empty.
    bodies.push(("/api/tasks/7/profile", "{}".to_owned()));
    bodies.push(("/api/tasks/7/approve", "not json".to_owned()));
    for (path, body) in bodies {
        let (status, answer) = phone.send(Method::Post, path, Some(&body));
        assert_eq!(
            (status, &answer["error"]),
            (400, &json!("bad_request")),
            "{path} {body}"
        );
    }
    let (status, _) = phone.send(Method::Get, "/api/tasks/7/profile", None);
    assert_eq!(status, 405);
    assert!(phone.calls().is_empty(), "{:?}", phone.calls());
}

#[test]
fn an_empty_approve_or_retry_keeps_the_asked_profile() {
    let phone = Phone::on();
    for path in ["/api/tasks/7/approve", "/api/tasks/7/retry"] {
        for body in [None, Some("{}"), Some("{\"profile\": null}")] {
            let (status, answer) = phone.send(Method::Post, path, body);
            assert_eq!(status, 200, "{path}: {answer}");
            let call = phone.calls().pop().unwrap();
            assert!(call.ends_with("(7, None)"), "{call}");
        }
    }
}

#[test]
fn a_limits_edit_marks_each_side_without_profiles() {
    let phone = Phone::on();
    let cases = [
        (None, None, "was: true, new: true"),
        // An open page from before the update: `was` echoes the computer's
        // limits, `limits` has no list.
        (Some(&["work"][..]), None, "was: false, new: true"),
        (None, Some(&[][..]), "was: true, new: false"),
        (
            Some(&["work"][..]),
            Some(&["work"][..]),
            "was: false, new: false",
        ),
    ];
    for (was, new, omitted) in cases {
        let body = edit_body(limits_body(3, was), limits_body(2, new));
        let (status, answer) = phone.send(Method::Post, "/api/tasks/7/limits", Some(&body));
        assert_eq!(status, 200, "{answer}");
        let call = phone.calls().pop().unwrap();
        assert!(
            call.contains(&format!("omitted: Omitted {{ {omitted} }}")),
            "{call}"
        );
    }

    // `was` as the ledger stored it; the new list sorted and listed once.
    let body = edit_body(
        limits_body(3, Some(&["work", "alt"][..])),
        limits_body(3, Some(&["work", "alt", "work"][..])),
    );
    let (status, _) = phone.send(Method::Post, "/api/tasks/7/limits", Some(&body));
    assert_eq!(status, 200);
    let call = phone.calls().pop().unwrap();
    assert!(
        call.contains("allowed_profiles: [\"work\", \"alt\"]"),
        "{call}"
    );
    assert!(
        call.contains("allowed_profiles: [\"alt\", \"work\"]"),
        "{call}"
    );
    assert_eq!(phone.calls().len(), cases.len() + 1);
}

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

fn limits(max_running: u32, profiles: &[&str]) -> Limits {
    Limits {
        max_running,
        max_total: 12,
        max_depth: 2,
        allowed_kinds: vec!["claude".into()],
        allowed_profiles: profiles.iter().map(|name| (*name).to_owned()).collect(),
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

#[test]
fn an_older_apps_edit_never_widens_the_stored_list() {
    let dir = tempfile::tempdir().unwrap();
    let ledger = dir.path().join("ledger.sqlite3");
    let mut store = Store::open(&ledger).unwrap();
    let id = root(&mut store, &limits(3, &["work"]));

    // As the route parses an older app's edit: no list on either side.
    let both = Omitted {
        was: true,
        new: true,
    };
    let (mut was, mut new) = (limits(3, &[]), limits(2, &[]));
    tasks::keep_profiles(&ledger, id, both, &mut was, &mut new).unwrap();
    assert_eq!(was, limits(3, &["work"]));
    assert_eq!(new, limits(2, &["work"]));
    // A side that sent its list keeps it.
    let only_new = Omitted {
        was: false,
        new: true,
    };
    let (mut sent, mut kept) = (limits(3, &["alt"]), limits(2, &[]));
    tasks::keep_profiles(&ledger, id, only_new, &mut sent, &mut kept).unwrap();
    assert_eq!(sent, limits(3, &["alt"]));
    assert_eq!(kept, limits(2, &["work"]));
    // A lowering on a starting root, with the list kept: no `limits_changed`.
    with_env(&ledger, |env| tasks::edit(env, id, &was, &new)).unwrap();
    assert_eq!(store.limits(id).unwrap(), Some(limits(2, &["work"])));

    // Emptying the list allows any profile: a raise, so a running root only.
    let any = limits(2, &[]);
    let refused = with_env(&ledger, |env| tasks::edit(env, id, &new, &any)).unwrap_err();
    assert!(matches!(refused, Error::NotRunning { .. }), "{refused:?}");
    assert!(
        store
            .transition(
                id,
                &[TaskState::Starting],
                TaskState::Running,
                ReasonChange::Keep,
                Utc::now()
            )
            .unwrap()
    );
    with_env(&ledger, |env| tasks::edit(env, id, &new, &any)).unwrap();
    assert_eq!(store.limits(id).unwrap(), Some(any));
}

#[test]
fn the_profile_list_carries_names_and_the_disabled_flag_only() {
    assert_eq!(tasks::profile_names(None), json!([]));
    let home = tempfile::tempdir().unwrap();
    let dir = crate::claude_swap::profiles_dir(home.path());
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["work", "alt"] {
        let account = json!({ "email": format!("{name}@example.com"), "token": "secret-token" });
        std::fs::write(dir.join(format!("{name}.json")), account.to_string()).unwrap();
    }
    std::fs::write(dir.join(".disabled.json"), json!(["alt"]).to_string()).unwrap();
    let cache = json!({ "work|work@example.com": { "limits": [["5 giờ", 40.0]] } });
    std::fs::write(dir.join(".usage-cache.json"), cache.to_string()).unwrap();

    let names = tasks::profile_names(Some(home.path()));
    assert_eq!(
        names,
        json!([
            { "name": "alt", "disabled": true },
            { "name": "work", "disabled": false },
        ])
    );
    let text = names.to_string();
    for hidden in ["example.com", "email", "secret-token"] {
        assert!(!text.contains(hidden), "{hidden}: {text}");
    }
}

#[test]
fn a_rows_profiles_are_names_and_never_an_email() {
    let mut row = task(2, Some(1), TaskState::Running);
    row.profile = Some("work".into());
    row.launch_profile = Some("alt".into());
    let summary = tasks::summary(&row);
    assert_eq!(summary["profile"], "work");
    assert_eq!(summary["launch_profile"], "alt");
    let detail = tasks::detail(&row, &[], Some(&limits(3, &["work"])));
    assert_eq!(detail["task"]["launch_profile"], "alt");
    assert_eq!(detail["limits"]["allowed_profiles"], json!(["work"]));
    for value in [summary, detail] {
        assert!(!value.to_string().contains("email"), "{value}");
    }
}

#[test]
fn profile_refusals_have_their_own_codes() {
    use crate::tasks::Error as Engine;
    let cases = [
        (
            Error::NoSuchProfile {
                name: "gone".into(),
            },
            400,
            "bad_request",
        ),
        (
            Error::Engine(Engine::ProfileUnavailable {
                name: "gone".into(),
            }),
            409,
            "profile_unavailable",
        ),
        (
            Error::Engine(Engine::NoAllowedProfile { root: 1 }),
            409,
            "no_allowed_profile",
        ),
        (
            Error::Engine(Engine::UnknownProfile {
                name: "gone".into(),
                allowed: vec!["work".into()],
            }),
            400,
            "bad_request",
        ),
        (
            Error::Engine(Engine::ProfileDisabled { name: "alt".into() }),
            400,
            "bad_request",
        ),
        (
            Error::Engine(Engine::SameProfile {
                id: 4,
                name: "work".into(),
            }),
            409,
            "same_profile",
        ),
        (
            Error::Engine(Engine::NotClaude { id: 4 }),
            409,
            "not_claude",
        ),
        (Error::Engine(Engine::OnHost { id: 4 }), 409, "on_host"),
        (
            Error::Engine(Engine::NoOtherProfile { id: 4 }),
            409,
            "no_other_profile",
        ),
        (
            Error::Engine(Engine::ConversationNotShared { id: 4 }),
            409,
            "conversation_not_shared",
        ),
        (
            Error::Engine(Engine::StopFailed { id: 4 }),
            409,
            "stop_failed",
        ),
        (
            Error::Engine(Engine::SwitchInProgress { id: 4 }),
            409,
            "switch_in_progress",
        ),
    ];
    for (error, status, code) in cases {
        let label = format!("{error:?}");
        let response = tasks::response(error);
        let body: Value = serde_json::from_slice(&response.body).unwrap();
        assert_eq!(
            (response.status, &body["error"]),
            (status, &json!(code)),
            "{label}"
        );
    }
}

#[test]
fn a_failed_switch_says_so_without_its_cause() {
    let failed = crate::tasks::Error::SwitchFailed {
        id: 4,
        restored: true,
        source: Box::new(crate::tasks::Error::LaunchThread(std::io::Error::other(
            "/home/someone/.config/claude-cli-profiles/work",
        ))),
    };
    let response = tasks::response(Error::Engine(failed));
    let text = String::from_utf8(response.body).unwrap();
    assert_eq!(response.status, 502, "{text}");
    assert!(text.contains("switch_failed"), "{text}");
    assert!(!text.contains("someone"), "{text}");
}
