//! The phone API's route table: every route has a row with both policy
//! columns, the writes open to any device are the reviewed list, a path
//! missing from its table is refused before its handler runs, and every path
//! the phone app and the web app call has a row.
use super::api::{HOST, Stub, request};
use super::notices::TEST_LOCK;
use crate::remote::{
    api::{
        Api,
        route_spec::{Approval, PreLogin, RouteSpec, is_param},
        router::{Group, Lookup, TABLES, Table, lookup},
    },
    config::Settings,
    devices::Store,
    http::{Method, Reply, Request},
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    sync::{Arc, PoisonError},
    time::Instant,
};

/// The writes any paired device may make, approved or not, as the plan's
/// review listed them. Every other write needs an approved device. Pairing
/// is answered before a device exists, so approval cannot apply to it.
const REVIEWED_ANY: &[&str] = &[
    "/api/agents/favorite",
    "/api/command",
    // Classified inside: what changes much refuses or confirms on the computer.
    "/api/control",
    "/api/pair",
    "/api/panes/rename",
    // Signs a nonce before pairing, when no device exists yet.
    "/api/peer/hello",
    "/api/stop",
    "/api/tabs/rename",
    "/api/terminal/click",
    "/api/terminal/file",
    "/api/terminal/focus",
    "/api/terminal/image",
    "/api/terminal/input",
    "/api/terminal/scroll",
    "/api/terminal/scrollback",
    "/api/unpair",
    "/api/usage/refresh",
    "/api/workspaces/rename",
    "/api/worktrees/new",
];

/// The writes that answer before login: terminal typing, dispatch, the
/// autopilot's stop, unpairing, and writes that only read.
const BEFORE_LOGIN_WRITES: &[&str] = &[
    "/api/agents/peek",
    "/api/agents/{pane}/prompt",
    "/api/changes/scope",
    "/api/checkpoints/diff",
    "/api/claude/activity",
    "/api/claude/sub_agents",
    "/api/command",
    // Answers before login only with the start at boot switch, like the router.
    "/api/control",
    "/api/cost/refresh",
    // Signs a nonce, so the controlling computer knows the far end.
    "/api/peer/hello",
    "/api/stop",
    "/api/terminal/click",
    "/api/terminal/file",
    "/api/terminal/focus",
    "/api/terminal/image",
    "/api/terminal/input",
    "/api/terminal/scroll",
    "/api/terminal/scrollback",
    "/api/unpair",
    "/api/usage/refresh",
];

fn rows() -> impl Iterator<Item = (Group, &'static RouteSpec)> {
    TABLES
        .iter()
        .flat_map(|table| table.specs.iter().map(|spec| (table.group, spec)))
}

/// A concrete path for `spec`, its `{name}` filled with `1`.
fn sample(spec: &RouteSpec) -> String {
    spec.path
        .split('/')
        .map(|segment| if is_param(segment) { "1" } else { segment })
        .collect::<Vec<_>>()
        .join("/")
}

#[test]
fn every_row_is_one_api_path_with_at_most_one_placeholder() {
    let mut groups = BTreeSet::new();
    for (group, spec) in rows() {
        groups.insert(format!("{group:?}"));
        assert!(spec.path.starts_with("/api/"), "{spec:?}");
        let params = spec.path.split('/').filter(|s| is_param(s)).count();
        assert!(params <= 1, "{spec:?}");
        for segment in spec.path.split('/').filter(|s| !is_param(s)) {
            assert!(!segment.contains(['{', '}']), "{spec:?}");
        }
    }
    let every = [
        Group::Api,
        Group::Cleanup,
        Group::ClaudeCommands,
        Group::Tasks,
        Group::Devloop,
        Group::Peek,
    ];
    for group in every {
        assert!(
            groups.contains(&format!("{group:?}")),
            "{group:?} has no rows"
        );
    }
}

#[test]
fn no_two_rows_answer_the_same_path_and_no_path_spans_two_groups() {
    let all: Vec<_> = rows().collect();
    for (i, (group, spec)) in all.iter().enumerate() {
        for (other_group, other) in &all[i + 1..] {
            let overlaps =
                other.capture(&sample(spec)).is_some() || spec.capture(&sample(other)).is_some();
            if !overlaps {
                continue;
            }
            assert_ne!(spec.method, other.method, "{spec:?} and {other:?}");
            assert_eq!(group, other_group, "{spec:?} and {other:?}");
        }
    }
}

#[test]
fn reads_answer_any_device_and_the_writes_that_do_are_the_reviewed_list() {
    let mut any_writes = BTreeSet::new();
    for (_, spec) in rows() {
        match spec.method {
            Method::Get => assert_eq!(spec.approval, Approval::Any, "{spec:?}"),
            Method::Post if spec.approval == Approval::Any => {
                any_writes.insert(spec.path);
            }
            Method::Post => {}
        }
    }
    let reviewed: BTreeSet<&str> = REVIEWED_ANY.iter().copied().collect();
    assert_eq!(any_writes, reviewed);
}

#[test]
fn exception_and_approval_flag_routes_need_an_approved_device_and_a_login() {
    let gated = |spec: &RouteSpec| {
        spec.method == Method::Post
            && (spec.path.starts_with("/api/cleanup")
                || spec.path.starts_with("/api/tasks/{id}/")
                || [
                    "/api/agents/close",
                    "/api/claude/commands/send",
                    "/api/decide",
                    "/api/pr/merge",
                    "/api/profile",
                    "/api/tabs/close",
                    "/api/tasks",
                ]
                .contains(&spec.path))
    };
    let mut seen = 0;
    for (_, spec) in rows().filter(|(_, spec)| gated(spec)) {
        seen += 1;
        assert_eq!(spec.approval, Approval::ApprovedOnly, "{spec:?}");
        assert_eq!(spec.pre_login, PreLogin::Refuse, "{spec:?}");
    }
    assert!(seen > 0);
}

#[test]
fn before_login_only_reads_typing_dispatch_and_stop_answer_and_pairing_needs_an_ssh_code() {
    let mut writes = BTreeSet::new();
    let mut ssh = Vec::new();
    for (_, spec) in rows() {
        match (spec.pre_login, spec.method) {
            (PreLogin::AllowSshCode, _) => ssh.push(spec.path),
            (PreLogin::Allow, Method::Post) => {
                writes.insert(spec.path);
            }
            (PreLogin::Allow | PreLogin::Refuse, _) => {}
        }
    }
    assert_eq!(ssh, ["/api/pair"]);
    let listed: BTreeSet<&str> = BEFORE_LOGIN_WRITES.iter().copied().collect();
    assert_eq!(writes, listed);
    let stop = rows().find(|(_, spec)| spec.path == "/api/stop");
    assert_eq!(stop.map(|(_, spec)| spec.pre_login), Some(PreLogin::Allow));
}

#[test]
fn lookup_finds_a_row_its_method_or_nothing() {
    assert_eq!(lookup(TABLES, "/api/nothing", Method::Get), Lookup::Unknown);
    assert_eq!(
        lookup(TABLES, "/api/stop", Method::Get),
        Lookup::WrongMethod(Method::Post)
    );
    assert_eq!(
        lookup(TABLES, "/api/tasks/7/cancel", Method::Get),
        Lookup::GroupMethod {
            group: Group::Tasks,
            spec: RouteSpec::strictest("/api/tasks/{id}/cancel", Method::Get),
        }
    );
    let Lookup::Found { group, param, spec } =
        lookup(TABLES, "/api/agents/w1:p2/prompt", Method::Post)
    else {
        panic!("no prompt row");
    };
    assert_eq!((group, param), (Group::Api, Some("w1:p2")));
    assert_eq!(spec.path, "/api/agents/{pane}/prompt");
    // An empty segment is still the handler's to refuse; a slash is not a segment.
    assert!(matches!(
        lookup(TABLES, "/api/pr/log/", Method::Get),
        Lookup::Found {
            param: Some(""),
            ..
        }
    ));
    assert_eq!(
        lookup(TABLES, "/api/agents/a/b/prompt", Method::Get),
        Lookup::Unknown
    );
    assert_eq!(lookup(TABLES, "/api/tasksx", Method::Get), Lookup::Unknown);
}

#[test]
fn a_group_path_asked_with_a_method_without_a_row_carries_the_strictest_spec() {
    let mut seen = 0;
    for (group, spec) in rows().filter(|(group, _)| *group != Group::Api) {
        let path = sample(spec);
        for method in [Method::Get, Method::Post] {
            match lookup(TABLES, &path, method) {
                Lookup::Found { .. } => {}
                Lookup::GroupMethod {
                    group: answers,
                    spec: strictest,
                } => {
                    seen += 1;
                    assert_eq!(answers, group, "{method:?} {path}");
                    assert_eq!(strictest.method, method, "{method:?} {path}");
                    assert_eq!(strictest.path, spec.path, "{method:?} {path}");
                    assert_eq!(strictest.approval, Approval::ApprovedOnly, "{path}");
                    assert_eq!(strictest.pre_login, PreLogin::Refuse, "{path}");
                }
                other => panic!("{method:?} {path}: {other:?}"),
            }
        }
    }
    assert!(seen > 0);
}

struct Phone {
    api: Api,
    now: Instant,
    stub: Arc<Stub>,
    token: String,
    _dir: tempfile::TempDir,
}

impl Phone {
    fn new(routes: &'static [Table]) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(Some(dir.path().to_owned())));
        let stub = Arc::new(Stub::default());
        let settings = Settings {
            allow_terminal: true,
            ..Settings::default()
        };
        let api = Api::new(settings, store.clone(), stub.clone()).with_routes(routes);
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

    fn request(&self, method: Method, path: &str) -> Request {
        let body = (method == Method::Post).then_some("{}");
        let mut request = request(method, path, HOST, Some(&self.token), body);
        let kind = match path {
            "/api/terminal/image" => Some("image/png"),
            "/api/terminal/file" => Some("application/octet-stream"),
            _ => None,
        };
        if let Some(kind) = kind {
            for (name, value) in &mut request.headers {
                if name == "content-type" {
                    kind.clone_into(value);
                }
            }
        }
        request
    }

    fn send(&self, method: Method, path: &str) -> (u16, Value) {
        let response = self
            .api
            .handle(&self.request(method, path), self.now, 1_700_000_000);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    fn calls(&self) -> Vec<String> {
        self.stub.calls.lock().unwrap().clone()
    }
}

/// The router's own refusal of a path no table has.
fn router_404(answer: &(u16, Value)) -> bool {
    answer.0 == 404 && answer.1 == json!({ "error": "not_found", "message": "Not found" })
}

#[test]
fn every_row_reaches_a_handler() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    for (_, spec) in rows() {
        let path = sample(spec);
        // Pairing and the peer hello are answered before the token (the
        // hello on the peer listener only), the feed by `reply`.
        if matches!(spec.path, "/api/pair" | "/api/peer/hello" | "/api/stream") {
            continue;
        }
        let phone = Phone::new(TABLES);
        let answer = phone.send(spec.method, &path);
        assert!(!router_404(&answer), "{spec:?}: {answer:?}");
        assert_ne!(answer.0, 405, "{spec:?}: {answer:?}");
    }
    let phone = Phone::new(TABLES);
    let feed = Arc::new(phone.api);
    let reply = feed.reply(
        &request(Method::Get, "/api/stream", HOST, Some(&phone.token), None),
        phone.now,
        1_700_000_000,
    );
    assert!(matches!(reply, Reply::Stream(_)));
}

#[test]
fn a_method_without_a_row_never_reaches_the_app() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    for (_, spec) in rows() {
        let path = sample(spec);
        let other = match spec.method {
            Method::Get => Method::Post,
            Method::Post => Method::Get,
        };
        if matches!(lookup(TABLES, &path, other), Lookup::Found { .. }) {
            continue;
        }
        let phone = Phone::new(TABLES);
        let (status, answer) = phone.send(other, &path);
        // These two answered 404 to a POST before the table and still do;
        // the phone listener has no peer hello at all.
        let expected = if matches!(
            path.as_str(),
            "/api/ports" | "/api/stream" | "/api/peer/hello"
        ) {
            (404, json!("not_found"))
        } else {
            (405, json!("method"))
        };
        assert_eq!(
            (status, answer["error"].clone()),
            expected,
            "{other:?} {path}"
        );
        assert!(phone.calls().is_empty(), "{other:?} {path}");
    }
}

/// `TABLES` without the rows that answer `path`, kept for the test's life.
fn tables_without(path: &str) -> &'static [Table] {
    let tables: Vec<Table> = TABLES
        .iter()
        .map(|table| {
            let specs: Vec<RouteSpec> = table
                .specs
                .iter()
                .filter(|spec| spec.capture(path).is_none())
                .copied()
                .collect();
            Table {
                group: table.group,
                specs: Box::leak(specs.into_boxed_slice()),
            }
        })
        .collect();
    Box::leak(tables.into_boxed_slice())
}

#[test]
fn a_route_missing_from_its_table_is_refused_before_its_handler() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let probes = [
        (Group::Api, Method::Post, "/api/stop"),
        (Group::Api, Method::Get, "/api/agents/w1:p1/last-reply"),
        (Group::Cleanup, Method::Get, "/api/cleanup"),
        (Group::ClaudeCommands, Method::Get, "/api/claude/commands"),
        (Group::Tasks, Method::Post, "/api/tasks/7/cancel"),
        (Group::Devloop, Method::Get, "/api/caffeine"),
        (Group::Peek, Method::Post, "/api/agents/peek"),
    ];
    for (group, method, path) in probes {
        let found = lookup(TABLES, path, method);
        assert!(
            matches!(found, Lookup::Found { group: g, .. } if g == group),
            "{path}: {found:?}"
        );
        let whole = Phone::new(TABLES);
        assert!(!router_404(&whole.send(method, path)), "{path}");
        let missing = Phone::new(tables_without(path));
        let answer = missing.send(method, path);
        assert!(router_404(&answer), "{path}: {answer:?}");
        assert!(missing.calls().is_empty(), "{path}: {:?}", missing.calls());
    }
}

/// Every `.kt` and `.js` file under `dir`.
fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path
            .extension()
            .is_some_and(|extension| extension == "kt" || extension == "js")
        {
            found.push(path);
        }
    }
}

/// The `/api/` string literals in `text`, their interpolations (`$id`,
/// `${..}`, `<pane>`) as `1`, and whether each ends where the code appends
/// an id to it.
fn api_literals(text: &str) -> Vec<(String, bool)> {
    let mut found = Vec::new();
    for quote in ['"', '\'', '`'] {
        let open = format!("{quote}/api/");
        let mut rest = text;
        while let Some(at) = rest.find(&open) {
            let body = &rest[at + 1..];
            let end = body.find(quote).unwrap_or(body.len());
            let literal = &body[..end];
            rest = &body[end..];
            let mut path = String::new();
            let mut chars = literal.chars().peekable();
            while let Some(c) = chars.next() {
                match c {
                    '$' if chars.peek() == Some(&'{') => {
                        chars.by_ref().find(|&c| c == '}');
                        path.push('1');
                    }
                    '$' => {
                        while chars
                            .next_if(|c| c.is_alphanumeric() || *c == '_')
                            .is_some()
                        {}
                        path.push('1');
                    }
                    '<' => {
                        chars.by_ref().find(|&c| c == '>');
                        path.push('1');
                    }
                    '?' => break,
                    c => path.push(c),
                }
            }
            let prefix = path.ends_with('/');
            found.push((path, prefix));
        }
    }
    found
}

#[test]
fn every_path_the_phone_and_web_apps_call_has_a_row() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = Vec::new();
    sources(&root.join("../../android/app/src/main/java"), &mut files);
    sources(&root.join("assets/remote"), &mut files);
    let mut seen = BTreeSet::new();
    for file in &files {
        let text = std::fs::read_to_string(file).unwrap();
        for (path, prefix) in api_literals(&text) {
            let covered = if prefix {
                rows().any(|(_, spec)| sample(spec).starts_with(&path))
            } else {
                [Method::Get, Method::Post]
                    .into_iter()
                    .any(|method| lookup(TABLES, &path, method) != Lookup::Unknown)
            };
            assert!(covered, "{} calls {path}, which has no row", file.display());
            seen.insert(path);
        }
    }
    // Guards against a moved directory leaving nothing to check.
    for known in [
        "/api/overview",
        "/api/pair",
        "/api/tasks",
        "/api/tasks/1/cancel",
        "/api/agents/1/prompt",
        "/api/terminal/input",
    ] {
        assert!(seen.contains(known), "{known} was not found in the apps");
    }
}
