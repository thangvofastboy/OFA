//! Renaming a tab from the phone: the token, the terminal's gate, the name's
//! limits, and what reaches the app.
use crate::remote::{
    api::{Api, Backend, Failure},
    config::Settings,
    devices::Store,
    http::{Method, Request},
    tab_rename::{self, MAX_TAB_NAME, Renamed},
    terminal::{Input, Screen},
};
use crate::{controls::Command, navigation::OwnedNavigationTarget};
use serde_json::{Value, json};
use std::{
    net::{IpAddr, Ipv4Addr},
    sync::{Arc, Mutex},
    time::Instant,
};

const HOST: &str = "127.0.0.1:7878";
const PATH: &str = "/api/tabs/rename";

/// A pane or workspace rename the route handed the app: what, id, name, host.
type Other = (Renamed, String, String, Option<String>);

/// Records the renames the route hands the app and answers as a given failure.
#[derive(Default)]
struct Renames {
    calls: Mutex<Vec<(String, String)>>,
    failure: Mutex<Option<Failure>>,
    others: Mutex<Vec<Other>>,
    worktrees: Mutex<Vec<(String, String)>>,
}

impl Backend for Renames {
    fn rename_tab(&self, tab_id: &str, name: &str) -> Result<Value, Failure> {
        self.calls
            .lock()
            .unwrap()
            .push((tab_id.to_owned(), name.to_owned()));
        match self.failure.lock().unwrap().take() {
            Some(failure) => Err(failure),
            None => Ok(json!({ "queued": true })),
        }
    }
    fn rename_on(
        &self,
        what: Renamed,
        id: &str,
        name: &str,
        host: Option<&str>,
    ) -> Result<Value, Failure> {
        self.others.lock().unwrap().push((
            what,
            id.to_owned(),
            name.to_owned(),
            host.map(str::to_owned),
        ));
        Ok(json!({ "queued": true }))
    }
    fn new_worktree(&self, workspace: &str, branch: &str) -> Result<Value, Failure> {
        self.worktrees
            .lock()
            .unwrap()
            .push((workspace.to_owned(), branch.to_owned()));
        Ok(json!({ "started": branch }))
    }
    fn agents(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn decide(&self, _: &[i64], _: bool) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn overview(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn queue(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn stop(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn screen(&self, _: Option<&str>, _: bool) -> Result<Option<Screen>, Failure> {
        Ok(None)
    }
    fn type_in(&self, _: Input, _: Option<String>) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn focus(&self, _: OwnedNavigationTarget) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn run(&self, _: Command) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn scroll(&self, _: i16) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn click(&self, _: u16, _: u32, _: &str, _: &str, _: bool) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn refresh_usage(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn ports(&self) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn send_image(&self, _: crate::remote::api::Image) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn paste_file(&self, _: std::path::PathBuf, _: Option<String>) -> Result<Value, Failure> {
        Ok(json!({}))
    }
    fn switch_profile(&self, _: &str) -> Result<Value, Failure> {
        Ok(json!({}))
    }
}

struct Phone {
    api: Api,
    now: Instant,
    renames: Arc<Renames>,
    token: String,
    _dir: tempfile::TempDir,
}

fn phone(allow_terminal: bool) -> Phone {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let renames = Arc::new(Renames::default());
    let settings = Settings {
        allow_terminal,
        bind: IpAddr::V4(Ipv4Addr::LOCALHOST),
        enabled: true,
        ..Settings::default()
    };
    let api = Api::new(settings, store.clone(), renames.clone());
    let now = Instant::now();
    let code = store.begin_pairing(now).unwrap();
    let paired = api.handle(
        &request(
            Method::Post,
            None,
            Some(&json!({ "code": code.digits, "name": "Phone" })),
            "/api/pair",
        ),
        now,
        1_700_000_000,
    );
    let paired: Value = serde_json::from_slice(&paired.body).unwrap();
    Phone {
        api,
        now,
        renames,
        token: paired["token"].as_str().unwrap().to_owned(),
        _dir: dir,
    }
}

fn request(method: Method, token: Option<&str>, body: Option<&Value>, path: &str) -> Request {
    let mut headers = vec![("host".to_owned(), HOST.to_owned())];
    if let Some(token) = token {
        headers.push(("authorization".to_owned(), format!("Bearer {token}")));
    }
    if method == Method::Post {
        headers.push(("content-type".to_owned(), "application/json".to_owned()));
        headers.push(("x-ofa-remote".to_owned(), "1".to_owned()));
    }
    Request {
        body: body.map(Value::to_string).unwrap_or_default().into_bytes(),
        headers,
        method,
        path: path.to_owned(),
        listener: crate::remote::http::Listener::Main,
        peer: None,
    }
}

impl Phone {
    fn rename(&self, body: &Value) -> (u16, Value) {
        self.send(request(Method::Post, Some(&self.token), Some(body), PATH))
    }

    fn send(&self, request: Request) -> (u16, Value) {
        let response = self.api.handle(&request, self.now, 1_700_000_000);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    fn calls(&self) -> Vec<(String, String)> {
        self.renames.calls.lock().unwrap().clone()
    }
}

#[test]
fn a_rename_reaches_the_app_with_the_name_trimmed() {
    let phone = phone(true);
    let (status, body) = phone.rename(&json!({ "tab_id": "t_1", "name": "  Build box \n" }));
    assert_eq!((status, &body["queued"]), (200, &json!(true)));
    assert_eq!(phone.calls(), [("t_1".to_owned(), "Build box".to_owned())]);
}

#[test]
fn a_name_may_be_as_long_as_the_limit_and_in_any_script() {
    let phone = phone(true);
    let longest = "đ".repeat(MAX_TAB_NAME);
    let (status, _) = phone.rename(&json!({ "tab_id": "t_1", "name": longest }));
    assert_eq!(status, 200);
    assert_eq!(phone.calls()[0].1, longest);
}

#[test]
fn it_needs_a_paired_phone() {
    let phone = phone(true);
    let (status, _) = phone.send(request(
        Method::Post,
        None,
        Some(&json!({ "tab_id": "t_1", "name": "x" })),
        PATH,
    ));
    assert_eq!(status, 401);
    let (status, _) = phone.send(request(
        Method::Post,
        Some("wrong"),
        Some(&json!({ "tab_id": "t_1", "name": "x" })),
        PATH,
    ));
    assert_eq!(status, 401);
    assert!(phone.calls().is_empty());
}

#[test]
fn it_is_behind_the_terminals_gate() {
    let phone = phone(false);
    let (status, body) = phone.rename(&json!({ "tab_id": "t_1", "name": "x" }));
    assert_eq!(
        (status, body["error"].as_str()),
        (403, Some("terminal_disabled"))
    );
    assert!(phone.calls().is_empty());
}

#[test]
fn it_is_a_post() {
    let phone = phone(true);
    let (status, _) = phone.send(request(Method::Get, Some(&phone.token), None, PATH));
    assert_eq!(status, 405);
}

#[test]
fn a_bad_request_is_refused_before_the_app_hears_of_it() {
    let phone = phone(true);
    let long = "x".repeat(MAX_TAB_NAME + 1);
    let too_long_id = "t".repeat(200);
    for body in [
        json!({}),
        json!({ "name": "x" }),
        json!({ "tab_id": "t_1" }),
        json!({ "tab_id": "", "name": "x" }),
        json!({ "tab_id": 7, "name": "x" }),
        json!({ "tab_id": too_long_id, "name": "x" }),
        json!({ "tab_id": "t_1", "name": 5 }),
        json!({ "tab_id": "t_1", "name": "" }),
        json!({ "tab_id": "t_1", "name": " \t " }),
        json!({ "tab_id": "t_1", "name": "a\nb" }),
        json!({ "tab_id": "t_1", "name": "a\u{1b}[31mb" }),
        json!({ "tab_id": "t_1", "name": "a\u{7f}b" }),
        json!({ "tab_id": "t_1", "name": long }),
    ] {
        let (status, answer) = phone.rename(&body);
        assert_eq!(
            (status, answer["error"].as_str()),
            (400, Some("bad_request")),
            "{body}"
        );
    }
    let (status, _) = phone.send(request(Method::Post, Some(&phone.token), None, PATH));
    assert_eq!(status, 400);
    assert!(phone.calls().is_empty());
}

#[test]
fn an_unknown_or_foreign_tab_is_a_conflict_not_a_missing_route() {
    // A 404 would read as an OFA without the route, "needs a newer OFA".
    let phone = phone(true);
    *phone.renames.failure.lock().unwrap() = Some(Failure::Refused("not here".into()));
    let (status, answer) = phone.rename(&json!({ "tab_id": "t_9", "name": "x" }));
    assert_eq!((status, answer["error"].as_str()), (409, Some("refused")));
}

#[test]
fn the_apps_other_failures_keep_their_codes() {
    let phone = phone(true);
    for (failure, status) in [(Failure::Busy, 503), (Failure::Unavailable, 504)] {
        *phone.renames.failure.lock().unwrap() = Some(failure);
        let (got, _) = phone.rename(&json!({ "tab_id": "t_1", "name": "x" }));
        assert_eq!(got, status);
    }
}

#[test]
fn the_name_check_says_why() {
    use serde_json::Value::{Null, String as Text};
    assert_eq!(tab_rename::name(None), Err(tab_rename::Error::Missing));
    assert_eq!(
        tab_rename::name(Some(&Null)),
        Err(tab_rename::Error::Missing)
    );
    assert_eq!(
        tab_rename::name(Some(&Text(" ".into()))),
        Err(tab_rename::Error::Empty)
    );
    assert_eq!(
        tab_rename::name(Some(&Text("a\tb".into()))),
        Err(tab_rename::Error::Control)
    );
    assert_eq!(
        tab_rename::name(Some(&Text("x".repeat(MAX_TAB_NAME + 1)))),
        Err(tab_rename::Error::TooLong)
    );
    assert_eq!(
        tab_rename::name(Some(&Text(" ok ".into()))),
        Ok("ok".to_owned())
    );
}

#[test]
fn a_pane_or_workspace_rename_reaches_the_app_with_its_own_id() {
    let phone = phone(true);
    let send = |path: &str, body: Value| {
        phone.send(request(Method::Post, Some(&phone.token), Some(&body), path))
    };
    let (status, _) = send(
        "/api/panes/rename",
        json!({ "pane_id": "p_1", "name": " api " }),
    );
    assert_eq!(status, 200);
    let (status, _) = send(
        "/api/workspaces/rename",
        json!({ "workspace_id": "w_1", "name": "web", "host_id": "desk" }),
    );
    assert_eq!(status, 200);
    // A tab's id does not rename a pane, and a name is checked as a tab's is.
    let (status, _) = send("/api/panes/rename", json!({ "tab_id": "t_1", "name": "x" }));
    assert_eq!(status, 400);
    let (status, _) = send(
        "/api/workspaces/rename",
        json!({ "workspace_id": "w_1", "name": "a\nb" }),
    );
    assert_eq!(status, 400);
    assert_eq!(
        *phone.renames.others.lock().unwrap(),
        [
            (Renamed::Pane, "p_1".to_owned(), "api".to_owned(), None),
            (
                Renamed::Workspace,
                "w_1".to_owned(),
                "web".to_owned(),
                Some("desk".to_owned())
            ),
        ]
    );
    assert!(phone.calls().is_empty());
}

#[test]
fn a_pane_or_workspace_rename_is_behind_the_terminals_gate() {
    let phone = phone(false);
    for (path, key) in [
        ("/api/panes/rename", "pane_id"),
        ("/api/workspaces/rename", "workspace_id"),
    ] {
        let body = json!({ key: "x_1", "name": "n" });
        let (status, _) = phone.send(request(Method::Post, Some(&phone.token), Some(&body), path));
        assert_eq!(status, 403, "{path}");
    }
    assert!(phone.renames.others.lock().unwrap().is_empty());
}

#[test]
fn a_new_worktree_reaches_the_app_with_a_checked_branch() {
    let phone = phone(true);
    let send = |body: Value| {
        phone
            .send(request(
                Method::Post,
                Some(&phone.token),
                Some(&body),
                "/api/worktrees/new",
            ))
            .0
    };
    assert_eq!(
        send(json!({ "workspace_id": "w_1", "branch": " fix/login " })),
        202
    );
    assert_eq!(send(json!({ "workspace_id": "w_1" })), 202);
    for bad in ["-x", "a..b", "a b", "HEAD", "x.lock"] {
        assert_eq!(
            send(json!({ "workspace_id": "w_1", "branch": bad })),
            400,
            "{bad}"
        );
    }
    assert_eq!(
        send(json!({ "workspace_id": "w_1", "branch": "a".repeat(201) })),
        400
    );
    assert_eq!(send(json!({ "workspace_id": "w_1", "branch": 3 })), 400);
    assert_eq!(send(json!({ "branch": "x" })), 400);
    assert_eq!(
        *phone.renames.worktrees.lock().unwrap(),
        [
            ("w_1".to_owned(), "fix/login".to_owned()),
            ("w_1".to_owned(), String::new()),
        ]
    );
}

#[test]
fn a_new_worktree_is_behind_the_terminals_gate() {
    let phone = phone(false);
    let body = json!({ "workspace_id": "w_1", "branch": "x" });
    let (status, _) = phone.send(request(
        Method::Post,
        Some(&phone.token),
        Some(&body),
        "/api/worktrees/new",
    ));
    assert_eq!(status, 403);
    assert!(phone.renames.worktrees.lock().unwrap().is_empty());
}
