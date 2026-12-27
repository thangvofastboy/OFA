//! The phone's agent task routes: every one behind the token and the
//! terminal gate, bounded, and answering with fixed refusals.
use super::api::{HOST, Stub, request};
use super::notices::TEST_LOCK;
use crate::ledger::{Limits, Reason, ReportStatus, Task, TaskState};
use crate::remote::{
    api::{Api, Failure},
    config::Settings,
    devices::Store,
    http::{MAX_BODY, Method},
    notices,
    tasks::{self, Error, Seen},
};
use chrono::{DateTime, TimeZone, Utc};
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};

const SECRET: &str = "0123456789abcdef";

pub(super) struct Phone {
    api: Api,
    now: Instant,
    stub: Arc<Stub>,
    token: String,
    _dir: tempfile::TempDir,
}

impl Phone {
    pub(super) fn with(settings: Settings) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(Some(dir.path().to_owned())));
        let stub = Arc::new(Stub::default());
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
        Self {
            api,
            now,
            stub,
            token: paired["token"].as_str().unwrap().to_owned(),
            _dir: dir,
        }
    }

    pub(super) fn on() -> Self {
        Self::with(Settings {
            allow_terminal: true,
            ..Settings::default()
        })
    }

    pub(super) fn off() -> Self {
        let phone = Self::with(Settings::default());
        assert!(!Settings::default().allow_terminal);
        phone
    }

    pub(super) fn send(&self, method: Method, path: &str, body: Option<&str>) -> (u16, Value) {
        self.send_with(method, path, body, Some(&self.token), &[])
    }

    pub(super) fn send_with(
        &self,
        method: Method,
        path: &str,
        body: Option<&str>,
        token: Option<&str>,
        headers: &[(&str, &str)],
    ) -> (u16, Value) {
        let mut req = request(method, path, HOST, token, body);
        for (name, value) in headers {
            req.headers.push(((*name).to_owned(), (*value).to_owned()));
        }
        let res = self.api.handle(&req, self.now, 1_700_000_000);
        let body = serde_json::from_slice(&res.body).unwrap_or(Value::Null);
        (res.status, body)
    }

    pub(super) fn calls(&self) -> Vec<String> {
        self.stub.calls.lock().unwrap().clone()
    }
}

pub(super) fn start_body() -> Value {
    json!({
        "goal": "Add CSV export",
        "workspace_id": "w-1",
        "kind": "claude",
        "model": "opus",
        "effort": "high",
        "limits": {
            "max_running": 3,
            "max_total": 12,
            "max_depth": 2,
            "allowed_kinds": ["Codex", "claude", "codex"],
        },
    })
}

/// Every path under `/api/tasks`, valid or not, with both methods.
fn every_route() -> Vec<(Method, &'static str, Option<String>)> {
    let start = Some(start_body().to_string());
    let paths = [
        "/api/tasks",
        "/api/tasks/",
        "/api/tasks/7",
        "/api/tasks/7/approve",
        "/api/tasks/7/deny",
        "/api/tasks/7/cancel",
        "/api/tasks/abc",
        "/api/tasks/0",
        "/api/tasks/-1",
        "/api/tasks/7/zzz",
        "/api/tasks/7/approve/x",
        "/api/tasks/99999999999999999999",
    ];
    paths
        .iter()
        .flat_map(|path| {
            [
                (Method::Get, *path, None),
                (Method::Post, *path, Some("{}".to_owned())),
                (Method::Post, *path, start.clone()),
            ]
        })
        .collect()
}

/// The refusal `path` gets from a gate answering `status` and `error`: a path
/// with no row in the route table is refused before any gate, as not found.
fn refused_as(path: &str, status: u16, error: &str) -> (u16, Value) {
    if matches!(path, "/api/tasks/7/zzz" | "/api/tasks/7/approve/x") {
        return (404, json!("not_found"));
    }
    (status, json!(error))
}

#[test]
fn every_task_route_is_refused_with_the_terminal_off() {
    let phone = Phone::off();
    for (method, path, body) in every_route() {
        let (status, answer) = phone.send(method, path, body.as_deref());
        assert_eq!(
            (status, answer["error"].clone()),
            refused_as(path, 403, "terminal_disabled"),
            "{method:?} {path}"
        );
    }
    assert!(phone.calls().is_empty(), "{:?}", phone.calls());
}

#[test]
fn without_a_token_no_task_route_answers() {
    // A missing token counts toward the lockout too, so each route gets a
    // fresh server.
    for (method, path, body) in every_route() {
        let phone = Phone::on();
        let (status, _) = phone.send_with(method, path, body.as_deref(), None, &[]);
        assert_eq!(status, 401, "{method:?} {path}");
        assert!(phone.calls().is_empty());
    }
    let phone = Phone::on();
    // A wrong token counts toward the lockout, so only one is sent.
    let (status, _) = phone.send_with(Method::Get, "/api/tasks", None, Some("not-a-token"), &[]);
    assert_eq!(status, 401);
    assert!(phone.calls().is_empty());
}

#[test]
fn a_set_secret_key_is_needed_on_every_task_route() {
    let settings = Settings::parse(&format!(
        "enabled = true\nallow_terminal = true\nterminal_secret = \"{SECRET}\""
    ))
    .unwrap();
    let phone = Phone::with(settings);
    for (method, path, body) in every_route() {
        let (status, answer) = phone.send(method, path, body.as_deref());
        assert_eq!(
            (status, answer["error"].clone()),
            refused_as(path, 403, "terminal_secret"),
            "{method:?} {path}"
        );
    }
    assert!(phone.calls().is_empty());
    let key = [("x-ofa-terminal-secret", SECRET)];
    let token = phone.token.clone();
    let (status, _) = phone.send_with(Method::Get, "/api/tasks", None, Some(&token), &key);
    assert_eq!(status, 200);
    assert_eq!(phone.calls(), ["tasks List"]);
}

#[test]
fn with_the_terminal_on_each_route_reaches_the_app_once() {
    let phone = Phone::on();
    let cases = [
        (Method::Get, "/api/tasks", None, "tasks List"),
        (Method::Get, "/api/tasks/7", None, "tasks Show(7)"),
        (
            Method::Post,
            "/api/tasks/7/approve",
            Some("{}"),
            "tasks Approve(7, None)",
        ),
        (
            Method::Post,
            "/api/tasks/7/deny",
            Some("{}"),
            "tasks Deny(7)",
        ),
        (
            Method::Post,
            "/api/tasks/7/cancel",
            Some("{}"),
            "tasks Cancel(7)",
        ),
    ];
    for (method, path, body, call) in cases {
        let (status, answer) = phone.send(method, path, body);
        assert_eq!(status, 200, "{path}: {answer}");
        assert_eq!(phone.calls().last().map(String::as_str), Some(call));
    }
    // A write with no body is as good as `{}`: there is nothing to say.
    let (status, _) = phone.send(Method::Post, "/api/tasks/8/deny", None);
    assert_eq!(status, 200);
    assert_eq!(phone.calls().len(), cases.len() + 1);
}

#[test]
fn malformed_task_paths_and_methods_never_reach_the_app() {
    let phone = Phone::on();
    let cases = [
        (Method::Get, "/api/tasks/", 404),
        (Method::Get, "/api/tasks/abc", 404),
        (Method::Get, "/api/tasks/0", 404),
        (Method::Get, "/api/tasks/-1", 404),
        (Method::Get, "/api/tasks/+7", 404),
        (Method::Get, "/api/tasks/99999999999999999999", 404),
        (Method::Post, "/api/tasks/7/zzz", 404),
        (Method::Post, "/api/tasks/7/approve/x", 404),
        (Method::Post, "/api/tasks/7", 405),
        (Method::Get, "/api/tasks/7/approve", 405),
        (Method::Get, "/api/tasks/7/cancel", 405),
    ];
    for (method, path, expected) in cases {
        let body = (method == Method::Post).then_some("{}");
        let (status, _) = phone.send(method, path, body);
        assert_eq!(status, expected, "{method:?} {path}");
    }
    // Not a task path: falls through to the other routes.
    let (status, _) = phone.send(Method::Get, "/api/tasksx", None);
    assert_eq!(status, 404);
    assert!(phone.calls().is_empty(), "{:?}", phone.calls());
}

#[test]
fn a_new_task_carries_the_limits_the_form_showed() {
    let phone = Phone::on();
    let (status, answer) = phone.send(Method::Post, "/api/tasks", Some(&start_body().to_string()));
    assert_eq!(status, 200, "{answer}");
    let calls = phone.calls();
    let call = calls.last().unwrap();
    assert!(call.starts_with("tasks Start("), "{call}");
    assert!(call.contains("goal: \"Add CSV export\""), "{call}");
    assert!(call.contains("workspace: \"w-1\""), "{call}");
    assert!(call.contains("host: None"), "{call}");
    assert!(call.contains("kind: Claude"), "{call}");
    assert!(call.contains("model: Some(\"opus\")"), "{call}");
    // Kinds are parsed, named canonically, and listed once.
    assert!(
        call.contains("allowed_kinds: [\"claude\", \"codex\"]"),
        "{call}"
    );
    assert!(
        call.contains("max_running: 3, max_total: 12, max_depth: 2"),
        "{call}"
    );

    let mut with_host = start_body();
    with_host["host"] = json!("ssh-box");
    with_host["limits"]["budget_micro_usd"] = json!(5_000_000);
    with_host["goal"] = json!("  padded  ");
    let (status, _) = phone.send(Method::Post, "/api/tasks", Some(&with_host.to_string()));
    assert_eq!(status, 200);
    let calls = phone.calls();
    let call = calls.last().unwrap();
    assert!(call.contains("host: Some(\"ssh-box\")"), "{call}");
    assert!(call.contains("budget_micro_usd: Some(5000000)"), "{call}");
    assert!(call.contains("goal: \"padded\""), "{call}");
}

#[test]
fn a_new_task_out_of_bounds_is_refused_before_the_app_hears_of_it() {
    let phone = Phone::on();
    let mut cases: Vec<(&str, Value)> = Vec::new();
    let mut with = |label: &'static str, change: &dyn Fn(&mut Value)| {
        let mut body = start_body();
        change(&mut body);
        cases.push((label, body));
    };
    with("no goal", &|body| body["goal"] = Value::Null);
    with("empty goal", &|body| body["goal"] = json!("   "));
    with("long goal", &|body| body["goal"] = json!("x".repeat(4097)));
    with("goal not text", &|body| body["goal"] = json!(5));
    with("no workspace", &|body| body["workspace_id"] = Value::Null);
    with("empty workspace", &|body| body["workspace_id"] = json!(""));
    with("long workspace", &|body| {
        body["workspace_id"] = json!("w".repeat(200));
    });
    with("host not text", &|body| body["host"] = json!(1));
    with("long host", &|body| body["host"] = json!("h".repeat(200)));
    with("no kind", &|body| body["kind"] = Value::Null);
    with("unknown kind", &|body| body["kind"] = json!("nope"));
    with("long kind", &|body| body["kind"] = json!("c".repeat(100)));
    with("bad model", &|body| body["model"] = json!("opus; rm -rf /"));
    with("long model", &|body| body["model"] = json!("m".repeat(300)));
    with("bad effort", &|body| body["effort"] = json!("enormous"));
    with("no limits", &|body| body["limits"] = Value::Null);
    with("limits not object", &|body| body["limits"] = json!([1, 2]));
    with("no max_running", &|body| {
        body["limits"]
            .as_object_mut()
            .unwrap()
            .remove("max_running");
    });
    with("zero max_running", &|body| {
        body["limits"]["max_running"] = json!(0)
    });
    with("huge max_running", &|body| {
        body["limits"]["max_running"] = json!(33)
    });
    with("zero max_total", &|body| {
        body["limits"]["max_total"] = json!(0)
    });
    with("huge max_total", &|body| {
        body["limits"]["max_total"] = json!(257)
    });
    with("zero max_depth", &|body| {
        body["limits"]["max_depth"] = json!(0)
    });
    with("huge max_depth", &|body| {
        body["limits"]["max_depth"] = json!(33)
    });
    with("fractional limit", &|body| {
        body["limits"]["max_total"] = json!(2.5)
    });
    with("text limit", &|body| {
        body["limits"]["max_total"] = json!("12")
    });
    with("negative limit", &|body| {
        body["limits"]["max_depth"] = json!(-1)
    });
    with("no allowed_kinds", &|body| {
        body["limits"]
            .as_object_mut()
            .unwrap()
            .remove("allowed_kinds");
    });
    with("unknown allowed kind", &|body| {
        body["limits"]["allowed_kinds"] = json!(["claude", "nope"]);
    });
    with("allowed kind not text", &|body| {
        body["limits"]["allowed_kinds"] = json!([1]);
    });
    with("too many allowed kinds", &|body| {
        body["limits"]["allowed_kinds"] = json!(vec!["claude"; 33]);
    });
    with("negative budget", &|body| {
        body["limits"]["budget_micro_usd"] = json!(-1);
    });
    with("huge budget", &|body| {
        body["limits"]["budget_micro_usd"] = json!(1_000_000_000_000_001_i64);
    });
    for (label, body) in &cases {
        let (status, answer) = phone.send(Method::Post, "/api/tasks", Some(&body.to_string()));
        assert_eq!(
            (status, &answer["error"]),
            (400, &json!("bad_request")),
            "{label}: {answer}"
        );
    }
    // A body past the server's limit, and one that is not an object.
    let huge = json!({ "goal": "x".repeat(MAX_BODY) }).to_string();
    for body in [huge.as_str(), "[]", "not json"] {
        let (status, _) = phone.send(Method::Post, "/api/tasks", Some(body));
        assert_eq!(status, 400);
    }
    assert!(phone.calls().is_empty(), "{:?}", phone.calls());
}

#[test]
fn the_apps_failures_become_fixed_refusals() {
    let phone = Phone::on();
    *phone.stub.failure.lock().unwrap() = Some(Failure::Busy);
    let (status, answer) = phone.send(Method::Get, "/api/tasks", None);
    assert_eq!((status, &answer["error"]), (503, &json!("busy")));

    let body = |response: crate::remote::http::Response| {
        let value: Value = serde_json::from_slice(&response.body).unwrap();
        (response.status, value)
    };
    let (status, answer) = body(tasks::response(Error::Engine(
        crate::tasks::Error::NotFound { id: 4 },
    )));
    assert_eq!((status, &answer["error"]), (404, &json!("not_found")));
    let (status, answer) = body(tasks::response(Error::Engine(
        crate::tasks::Error::NotWaiting { id: 4 },
    )));
    assert_eq!((status, &answer["error"]), (409, &json!("refused")));
    assert!(answer["message"].as_str().unwrap().contains('4'));
    let (status, answer) = body(tasks::response(Error::Engine(
        crate::tasks::Error::NotOpen { id: 4 },
    )));
    assert_eq!((status, &answer["error"]), (409, &json!("not_open")));
    let (status, answer) = body(tasks::response(Error::Starting));
    assert_eq!((status, &answer["error"]), (429, &json!("busy")));
    let (status, answer) = body(tasks::response(Error::NoLedger));
    assert_eq!((status, &answer["error"]), (503, &json!("unavailable")));
}

#[test]
fn a_refusal_never_carries_paths_or_causes() {
    let secret = "/home/someone/.secret/ledger.sqlite3";
    let prepare = || crate::ledger::Error::Prepare {
        path: secret.into(),
        source: std::io::Error::other("disk on fire at /home/someone"),
    };
    let launch = crate::tasks::Error::LaunchFailed {
        id: 3,
        marked: true,
        source: Box::new(crate::tasks::Error::Ledger(prepare())),
    };
    for error in [
        Error::Ledger(prepare()),
        Error::Engine(crate::tasks::Error::Ledger(prepare())),
        Error::Engine(launch),
        Error::Engine(crate::tasks::Error::LaunchThread(std::io::Error::other(
            "/home/someone",
        ))),
    ] {
        let response = tasks::response(error);
        let text = String::from_utf8(response.body).unwrap();
        assert!(response.status >= 500, "{text}");
        assert!(!text.contains("someone"), "{text}");
        assert!(!text.contains("fire"), "{text}");
    }
}

fn at(ms: i64) -> DateTime<Utc> {
    Utc.timestamp_millis_opt(ms).unwrap()
}

pub(super) fn task(id: i64, parent: Option<i64>, state: TaskState) -> Task {
    Task {
        id,
        root_id: parent.map_or(id, |_| 1),
        parent_id: parent,
        repo: "/home/someone/repo/.git".into(),
        title: "Design the export".into(),
        prompt: "Design the export button".into(),
        role: Some("design".into()),
        kind: "codex".into(),
        model: None,
        effort: Some("high".into()),
        profile: None,
        launch_profile: None,
        state,
        after_id: None,
        retry_of: None,
        host: Some("someone@box".into()),
        session: Some("default".into()),
        workspace: Some("w-9".into()),
        pane: Some("p-3".into()),
        terminal: Some("term-1".into()),
        agent_name: Some("ofa-agent-secret".into()),
        worktree: Some("/home/someone/repo-wt".into()),
        branch: Some("ofa/t2-design".into()),
        base: None,
        report: Some("Done; see **docs**".into()),
        report_status: Some(ReportStatus::Done),
        reason: None,
        notice_delivered: true,
        depth: u32::from(parent.is_some()),
        created_at: at(1_000),
        started_at: Some(at(2_000)),
        updated_at: at(3_000),
    }
}

#[test]
fn a_summary_shows_the_tree_and_never_paths_names_or_text() {
    let mut row = task(2, Some(1), TaskState::AwaitingApproval);
    row.reason = Some(Reason::MaxTotal);
    row.title = "t".repeat(1000);
    let summary = tasks::summary(&row);
    assert_eq!(summary["id"], 2);
    assert_eq!(summary["root_id"], 1);
    assert_eq!(summary["parent_id"], 1);
    assert_eq!(summary["state"], "awaiting_approval");
    assert_eq!(summary["reason"], "max_total");
    assert_eq!(summary["report_status"], "done");
    assert_eq!(summary["kind"], "codex");
    assert_eq!(summary["role"], "design");
    assert_eq!(summary["branch"], "ofa/t2-design");
    assert_eq!(summary["pane"], "p-3");
    assert_eq!(summary["created_at"], 1_000);
    assert_eq!(summary["started_at"], 2_000);
    assert_eq!(summary["updated_at"], 3_000);
    assert!(summary["title"].as_str().unwrap().chars().count() <= 200);
    // Whether it has a worktree and runs here, never where.
    assert_eq!(summary["worktree"], true);
    assert_eq!(summary["local"], false);
    assert_eq!(summary["retry_of"], Value::Null);
    let text = summary.to_string();
    for hidden in ["someone", "term-1", "ofa-agent-secret", "w-9", "default"] {
        assert!(!text.contains(hidden), "{hidden}: {text}");
    }
    for key in [
        "prompt",
        "report",
        "repo",
        "agent_name",
        "terminal",
        "session",
    ] {
        assert!(summary.get(key).is_none(), "{key}");
    }
}

#[test]
fn a_detail_carries_the_prompt_report_limits_and_children() {
    let root = task(1, None, TaskState::Running);
    let child = task(2, Some(1), TaskState::Done);
    let limits = Limits {
        max_running: 3,
        max_total: 12,
        max_depth: 2,
        allowed_kinds: vec!["claude".into()],
        allowed_profiles: Vec::new(),
        budget_micro_usd: None,
    };
    let detail = tasks::detail(&root, &[child], Some(&limits));
    assert_eq!(detail["task"]["prompt"], "Design the export button");
    assert_eq!(detail["task"]["report"], "Done; see **docs**");
    assert_eq!(detail["limits"]["max_total"], 12);
    assert_eq!(detail["limits"]["allowed_kinds"], json!(["claude"]));
    assert_eq!(detail["children"][0]["id"], 2);
    assert!(detail["children"][0].get("report").is_none());
    let text = detail.to_string();
    assert!(!text.contains("someone"), "{text}");
    assert!(!text.contains("company"), "{text}");
}

#[test]
fn notices_name_a_task_waiting_or_a_root_ended_once() {
    let since = at(2_500);
    let mut seen = Seen::default();
    let mut waiting = task(5, Some(1), TaskState::AwaitingApproval);
    waiting.reason = Some(Reason::KindNotAllowed);
    let ended = task(1, None, TaskState::Done); // updated at 3_000, after `since`
    let mut old = task(6, None, TaskState::Failed);
    old.updated_at = at(2_000);
    let child_done = task(7, Some(1), TaskState::Done);
    let running_root = task(8, None, TaskState::Running);
    let rows = [waiting, ended, old, child_done, running_root];

    let due = tasks::due(&rows, since, &mut seen);
    let kinds: Vec<(i64, &str)> = due
        .iter()
        .map(|notice| (notice.task_id, notice.kind))
        .collect();
    assert_eq!(kinds, [(5, "task_approval"), (1, "task_ended")]);
    for notice in &due {
        assert!(!notice.title.contains("Design"), "{}", notice.title);
        assert!(notice.title.contains(&notice.task_id.to_string()));
    }
    assert_eq!(due[0].body.as_deref(), Some("kind_not_allowed"));
    assert_eq!(due[1].body.as_deref(), Some("done"));
    assert!(tasks::due(&rows, since, &mut seen).is_empty());

    // Approved, then waiting again: a new state change is a new notice.
    let mut again = rows[0].clone();
    again.state = TaskState::Queued;
    assert!(tasks::due(&[again.clone()], since, &mut seen).is_empty());
    again.state = TaskState::AwaitingApproval;
    assert_eq!(tasks::due(&[again], since, &mut seen).len(), 1);
}

#[test]
fn a_task_notice_reaches_the_phone_with_its_id() {
    let _guard = TEST_LOCK
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    notices::clear_for_test();
    let before = notices::seq();
    notices::record_task(
        &tasks::TaskNotice {
            task_id: 41,
            kind: "task_approval",
            title: "Task 41 needs your approval".into(),
            body: Some("max_total".into()),
        },
        Instant::now(),
        1_700_000_000,
    );
    assert_ne!(notices::seq(), before);
    let snapshot = notices::snapshot();
    let item = &snapshot["items"][0];
    assert_eq!(item["task_id"], 41);
    assert_eq!(item["kind"], "task_approval");
    assert_eq!(item["body"], "max_total");
    notices::clear_for_test();
}
