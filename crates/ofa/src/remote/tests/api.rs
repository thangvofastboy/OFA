use crate::cleanup::{PhoneRefusal, PhoneRequest, ScanRef};
use crate::remote::{
    api::{Api, Backend, Failure, Image, host_allowed},
    cleanup, cleanup_auto,
    config::Settings,
    confirmed::{Outcome, Unconfirmable},
    devices::Store,
    http::{Method, Request},
    terminal::{Input, Screen},
};
use crate::{controls::Command, navigation::OwnedNavigationTarget};
use serde_json::{Value, json};
use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

pub(super) const HOST: &str = "127.0.0.1:7878";

/// Records what the phone asked and answers from fixed data.
#[derive(Default)]
pub(super) struct Stub {
    /// The Clean up drawer was open before the phone asked for it.
    pub(super) already_open: Mutex<bool>,
    /// Automatic clean up's config and state, kept in memory.
    pub(super) auto: super::cleanup_auto::Fake,
    pub(super) calls: Mutex<Vec<String>>,
    /// The remote confirms run, by the device that confirmed them.
    pub(super) confirmed: Mutex<Vec<String>>,
    /// What the next confirm's run answers instead of running.
    pub(super) confirm_next: Mutex<Option<Result<Outcome, Unconfirmable>>>,
    /// What `/api/control` ran: the command, its folder and caller, and who.
    pub(super) controls: Mutex<Vec<Relayed>>,
    pub(super) failure: Mutex<Option<Failure>>,
    /// The folders the app's panes are in, for a relayed `--repo`.
    pub(super) open: Mutex<Vec<std::path::PathBuf>>,
    /// What the window says to the next clean up removal or cancel.
    pub(super) refusal: Mutex<Option<PhoneRefusal>>,
}

impl Stub {
    fn answer(&self, name: &str, value: Value) -> Result<Value, Failure> {
        self.calls.lock().unwrap().push(name.to_owned());
        match self.failure.lock().unwrap().take() {
            Some(failure) => Err(failure),
            None => Ok(value),
        }
    }
}

/// One command `/api/control` ran.
#[derive(Debug)]
pub(super) struct Relayed {
    pub(super) base_dir: Option<std::path::PathBuf>,
    pub(super) caller: crate::control::Caller,
    pub(super) command: String,
    pub(super) device: String,
}

fn argo_pin() -> crate::remote::confirmed::k8s::ArgoPin {
    crate::remote::confirmed::k8s::ArgoPin {
        latest: Some(2),
        server: "argo (context prod)".to_owned(),
        synced: "abc123".to_owned(),
    }
}

impl Backend for Stub {
    fn resolve_confirm(
        &self,
        action: crate::control::Action,
    ) -> Result<Result<crate::remote::confirmed::Resolved, Unconfirmable>, Failure> {
        use crate::remote::confirmed::{Confirmed, Resolved};
        Ok(match action {
            crate::control::Action::Quit => Ok(Resolved {
                target: Confirmed::Quit,
                text: "Quit OFA\u{7}".to_owned(),
            }),
            crate::control::Action::RestoreCheckpoint { id } => Ok(Resolved {
                target: Confirmed::RestoreCheckpoint(
                    crate::remote::confirmed::checkpoint::Target {
                        checkout: crate::checkpoint::Checkout {
                            host: crate::usage::Host::Local,
                            repo_key: "/src/app/.git".to_owned(),
                            branch: "main".to_owned(),
                        },
                        checkout_path: std::path::PathBuf::from("/src/app"),
                        head: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                        id: id.clone(),
                        label: "snap".to_owned(),
                    },
                ),
                text: format!("Restore checkpoint {id} (snap) on branch main of app"),
            }),
            crate::control::Action::Push => Ok(Resolved {
                target: Confirmed::Push(crate::remote::confirmed::git::PushTarget {
                    branch: "feat/x".to_owned(),
                    checkout_path: std::path::PathBuf::from("/src/app"),
                    sha: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                }),
                text: "Push commit 0123456789 on branch feat/x to origin".to_owned(),
            }),
            crate::control::Action::PrCreate { title, body } => Ok(Resolved {
                target: Confirmed::PrCreate(crate::remote::confirmed::git::PrCreateTarget {
                    body,
                    branch: "feat/x".to_owned(),
                    checkout_path: std::path::PathBuf::from("/src/app"),
                    sha: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                    title,
                }),
                text: "Push commit 0123456789 on branch feat/x and create a pull request"
                    .to_owned(),
            }),
            crate::control::Action::PrComment { body } => Ok(Resolved {
                target: Confirmed::PrComment(crate::remote::confirmed::git::PrCommentTarget {
                    body,
                    head: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                    number: 42,
                    pr_id: "PR_1".to_owned(),
                }),
                text: "Post comment on pull request #42".to_owned(),
            }),
            crate::control::Action::PrReview { kind, body } => Ok(Resolved {
                target: Confirmed::PrReview(crate::remote::confirmed::git::PrReviewTarget {
                    body,
                    head: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                    kind,
                    number: 42,
                    pr_id: "PR_1".to_owned(),
                }),
                text: format!("Review ({}) pull request #42", kind.key()),
            }),
            crate::control::Action::K8sScale {
                context,
                namespace,
                deployment,
                replicas,
            } => Ok(Resolved {
                target: Confirmed::K8sScale(crate::remote::confirmed::k8s::K8sScaleTarget {
                    context: context.clone(),
                    deployment: deployment.clone(),
                    generation: 3,
                    namespace: namespace.clone(),
                    replicas,
                }),
                text: format!(
                    "Scale deployment {deployment} in {namespace} (context {context}) to {replicas} replicas"
                ),
            }),
            crate::control::Action::K8sRestart {
                context,
                namespace,
                deployment,
            } => Ok(Resolved {
                target: Confirmed::K8sRestart(crate::remote::confirmed::k8s::K8sRestartTarget {
                    context: context.clone(),
                    deployment: deployment.clone(),
                    generation: 3,
                    namespace: namespace.clone(),
                }),
                text: format!("Restart deployment {deployment} in {namespace} (context {context})"),
            }),
            crate::control::Action::ArgoSync { app } => Ok(Resolved {
                target: Confirmed::ArgoSync(crate::remote::confirmed::k8s::ArgoSyncTarget {
                    app: app.clone(),
                    pin: argo_pin(),
                }),
                text: format!("Sync Argo CD application {app} on argo (context prod)"),
            }),
            crate::control::Action::ArgoRollback { app, revision } => Ok(Resolved {
                target: Confirmed::ArgoRollback(
                    crate::remote::confirmed::k8s::ArgoRollbackTarget {
                        app: app.clone(),
                        pin: argo_pin(),
                        to: revision.unwrap_or(1),
                    },
                ),
                text: format!("Roll back Argo CD application {app} to deployment {revision:?}"),
            }),
            crate::control::Action::KillProcess { pane, pid } => Ok(Resolved {
                target: Confirmed::KillProcess(crate::remote::confirmed::process::Target {
                    name: "sleep".to_owned(),
                    pane: pane.clone(),
                    root: crate::processes::Identity {
                        pid: 100,
                        started: 1,
                    },
                    victim: crate::processes::Identity { pid, started: 2 },
                }),
                text: format!("Send SIGTERM to process sleep (PID {pid}) under pane {pane}"),
            }),
            crate::control::Action::PrQueue => Ok(Resolved {
                target: Confirmed::PrQueue(crate::remote::confirmed::git::PrQueueTarget {
                    head: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                    number: 42,
                    pr_id: "PR_1".to_owned(),
                }),
                text: "Add pull request #42 to the merge queue".to_owned(),
            }),
            crate::control::Action::CloseWorkspace { id } => Ok(Resolved {
                target: Confirmed::CloseWorkspace(
                    crate::remote::confirmed::worktree::CloseWorkspaceTarget {
                        boot_id: "boot-1".to_owned(),
                        endpoint: 0,
                        generation: 1,
                        label: id.clone(),
                        window: gpui::WindowId::from(1u64),
                        workspace_id: id.clone(),
                    },
                ),
                text: format!("Close workspace {id}"),
            }),
            crate::control::Action::CloseWindow { id } => Ok(Resolved {
                target: Confirmed::CloseWindow {
                    id: gpui::WindowId::from(id.unwrap_or(1)),
                },
                text: format!("Close OFA window {}", id.unwrap_or(1)),
            }),
            crate::control::Action::RemoveWorktree { id } => Ok(Resolved {
                target: Confirmed::RemoveWorktree(
                    crate::remote::confirmed::worktree::RemoveWorktreeTarget {
                        boot_id: "boot-1".to_owned(),
                        cwd: "/tmp/wt".to_owned(),
                        endpoint: 0,
                        generation: 1,
                        head: "0123456789abcdef0123456789abcdef01234567".to_owned(),
                        label: id.clone(),
                        path: std::path::PathBuf::from("/tmp/wt"),
                        window: gpui::WindowId::from(1u64),
                        workspace_id: id.clone(),
                    },
                ),
                text: format!("Remove clean worktree {id}"),
            }),
            crate::control::Action::TaskTidy { id } => Ok(Resolved {
                target: Confirmed::TaskTidy(crate::remote::confirmed::worktree::TaskTidyTarget {
                    root: id,
                    rows: vec![(2, "0123456789abcdef0123456789abcdef01234567".to_owned())],
                }),
                text: format!("Remove 1 merged, clean worktree(s) of task tree #{id}"),
            }),
            _ => Err(Unconfirmable::NotYet),
        })
    }

    fn run_confirmed(
        &self,
        _target: crate::remote::confirmed::Confirmed,
        device: &str,
    ) -> Result<Result<Outcome, Unconfirmable>, Failure> {
        let outcome = match self.confirm_next.lock().unwrap().take() {
            Some(Err(refused)) => return Ok(Err(refused)),
            Some(Ok(outcome)) => outcome,
            None => Outcome::Ran,
        };
        self.confirmed.lock().unwrap().push(device.to_owned());
        Ok(Ok(outcome))
    }

    fn open_folders(&self) -> Result<Vec<std::path::PathBuf>, Failure> {
        Ok(self.open.lock().unwrap().clone())
    }

    fn control(
        &self,
        command: crate::cli::control::ControlCommand,
        context: &crate::control::Context,
        device: &str,
    ) -> crate::Result<crate::control::Output> {
        self.controls.lock().unwrap().push(Relayed {
            base_dir: context.base_dir.clone(),
            caller: context.caller()?,
            command: format!("{command:?}"),
            device: device.to_owned(),
        });
        crate::control::Output::data("ran", &json!({ "ran": true }))
    }

    fn agents(&self) -> Result<Value, Failure> {
        self.answer("agents", json!({ "workspaces": [] }))
    }

    fn decide(&self, ids: &[i64], approve: bool) -> Result<Value, Failure> {
        self.answer(
            &format!("decide {ids:?} {approve}"),
            json!({ "accepted": ids.len() }),
        )
    }

    fn overview(&self) -> Result<Value, Failure> {
        self.answer(
            "overview",
            json!({ "company": "Shop", "mode": "supervised" }),
        )
    }

    fn queue(&self) -> Result<Value, Failure> {
        self.answer("queue", json!({ "items": [] }))
    }

    fn stop(&self) -> Result<Value, Failure> {
        self.answer("stop", json!({ "message": "stopped" }))
    }

    fn screen(&self, known: Option<&str>, _pane_only: bool) -> Result<Option<Screen>, Failure> {
        self.calls.lock().unwrap().push(format!("screen {known:?}"));
        match self.failure.lock().unwrap().take() {
            Some(failure) => Err(failure),
            None if known == Some("1:1") => Ok(None),
            None => Ok(Some(Screen {
                ansi: "\x1b[H\x1b[2Kok".to_owned(),
                colors: Default::default(),
                cols: 80,
                revision: "1:1".to_owned(),
                rows: 24,
                scroll_max: 0,
                scroll_offset: 0,
            })),
        }
    }

    fn type_in(&self, input: Input, _pane: Option<String>) -> Result<Value, Failure> {
        self.answer(&format!("type {input:?}"), json!({ "queued": true }))
    }
    fn focus(&self, target: OwnedNavigationTarget) -> Result<Value, Failure> {
        self.answer(&format!("focus {target:?}"), json!({ "queued": true }))
    }

    fn run(&self, command: Command) -> Result<Value, Failure> {
        self.answer(&format!("run {command:?}"), json!({ "queued": true }))
    }

    fn scroll(&self, lines: i16) -> Result<Value, Failure> {
        self.answer(&format!("scroll {lines}"), json!({ "queued": true }))
    }

    fn refresh_usage(&self) -> Result<Value, Failure> {
        self.answer("refresh_usage", json!({ "queued": true }))
    }

    fn ports(&self) -> Result<Value, Failure> {
        Ok(json!({ "ports": [] }))
    }

    fn paste_file(&self, _: std::path::PathBuf, _: Option<String>) -> Result<Value, Failure> {
        Ok(json!({}))
    }

    fn switch_profile(&self, name: &str) -> Result<Value, Failure> {
        self.answer(
            &format!("switch_profile {name}"),
            json!({ "current": name }),
        )
    }

    fn send_image(&self, image: Image) -> Result<Value, Failure> {
        self.answer(
            &format!("image {:?} {}", image.kind, image.bytes.len()),
            json!({ "queued": true }),
        )
    }

    fn click(
        &self,
        row: u16,
        offset: u32,
        _: &str,
        _: &str,
        pane_only: bool,
    ) -> Result<Value, Failure> {
        self.answer(
            &format!("click {row} {offset} {pane_only}"),
            json!({ "queued": true }),
        )
    }

    fn ask_cleanup(&self) -> Result<Value, Failure> {
        let mut asked = json!({ "asked": true });
        if *self.already_open.lock().unwrap() {
            asked["already_open"] = true.into();
        }
        self.answer("ask_cleanup", asked)
    }

    fn cleanup_view(&self) -> Result<Value, Failure> {
        self.answer(
            "cleanup_view",
            json!({
                "host": "user@b",
                "lines": [],
                "scan": { "id": 4, "window": "9" },
                "state": { "state": "report", "report": { "caches": {} }, "last_removal": null },
            }),
        )
    }

    fn cleanup_remove(&self, request: PhoneRequest) -> Result<u64, cleanup::Error> {
        self.answer(&format!("cleanup_remove {request:?}"), Value::Null)?;
        match self.refusal.lock().unwrap().take() {
            Some(refusal) => Err(refusal.into()),
            None => Ok(10),
        }
    }

    fn cleanup_cancel(&self, scan: ScanRef) -> Result<(), cleanup::Error> {
        self.answer(&format!("cleanup_cancel {scan:?}"), Value::Null)?;
        match self.refusal.lock().unwrap().take() {
            Some(refusal) => Err(refusal.into()),
            None => Ok(()),
        }
    }

    fn cleanup_auto_config(&self) -> Result<crate::config::Cleanup, Failure> {
        self.auto.config()
    }

    fn cleanup_auto_read(&self) -> Result<crate::housekeeping::state::Read, Failure> {
        self.auto.read()
    }

    fn cleanup_auto_update(
        &self,
        change: &mut dyn FnMut(&mut crate::housekeeping::state::State),
    ) -> cleanup_auto::Saved {
        self.auto.update(change)
    }

    fn cleanup_auto_write(&self, change: crate::config::AutoChange) -> cleanup_auto::Saved {
        self.auto.write(change)
    }

    fn cleanup_auto_run(
        &self,
        device: &str,
    ) -> Result<
        Result<crate::housekeeping::run::RunId, crate::housekeeping::state::SkipReason>,
        Failure,
    > {
        self.auto.run(device)
    }

    fn cleanup_auto_cancel(&self, run: crate::housekeeping::run::RunId) -> Result<bool, Failure> {
        self.auto.cancel(run)
    }

    fn cleanup_junk_write(&self, change: crate::config::JunkChange) -> cleanup_auto::Saved {
        self.auto.junk_write(change)
    }

    fn cleanup_junk_run(
        &self,
        device: &str,
    ) -> Result<Result<(), crate::housekeeping::state::SkipReason>, Failure> {
        self.auto.junk_run(device)
    }

    fn cleanup_ai_pick(&self) -> Result<Value, cleanup::Error> {
        if let Some(refusal) = self.refusal.lock().unwrap().take() {
            return Err(refusal.into());
        }
        self.answer(
            "cleanup_ai_pick",
            json!({ "ids": [0, 2], "source": "rules", "summary": "Selected 2 safe items." }),
        )
        .map_err(Into::into)
    }

    fn tasks(&self, call: super::super::tasks::Call) -> Result<Value, super::super::tasks::Error> {
        Ok(self.answer(&format!("tasks {call:?}"), json!({ "tasks": [] }))?)
    }

    fn devloop(&self, call: super::super::devloop::Call) -> Result<Value, Failure> {
        let label = match &call {
            super::super::devloop::Call::CaffeineGet => "devloop caffeine_get".to_owned(),
            super::super::devloop::Call::CaffeineSet(m) => format!("devloop caffeine_set {m:?}"),
            super::super::devloop::Call::ReviewFeedback { notes } => {
                format!("devloop review_feedback {}", notes.len())
            }
            other => format!("devloop {other:?}"),
        };
        self.answer(
            &label,
            json!({
                "state": "off",
                "sent": true,
                "items": [],
                "repositories": [],
                "runs": [],
                "notes": [],
                "lessons": [],
                "checkpoints": [],
                "plan": [],
                "sub_agents": [],
                "shells": [],
                "files": [],
            }),
        )
    }
}

struct Fixture {
    api: Api,
    now: Instant,
    stub: Arc<Stub>,
    store: Arc<Store>,
    _dir: tempfile::TempDir,
}

fn fixture(approve: bool) -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let stub = Arc::new(Stub::default());
    let settings = Settings {
        allow_approve: approve,
        ..Settings::default()
    };
    Fixture {
        api: Api::new(settings, store.clone(), stub.clone()),
        now: Instant::now(),
        stub,
        store,
        _dir: dir,
    }
}

pub(super) fn request(
    method: Method,
    path: &str,
    host: &str,
    token: Option<&str>,
    body: Option<&str>,
) -> Request {
    let mut headers = vec![("host".to_owned(), host.to_owned())];
    if let Some(token) = token {
        headers.push(("authorization".to_owned(), format!("Bearer {token}")));
    }
    if body.is_some() || method == Method::Post {
        headers.push(("content-type".to_owned(), "application/json".to_owned()));
        headers.push(("x-ofa-remote".to_owned(), "1".to_owned()));
    }
    Request {
        body: body.unwrap_or("").as_bytes().to_vec(),
        headers,
        method,
        path: path.to_owned(),
        listener: crate::remote::http::Listener::Main,
        peer: None,
    }
}

impl Fixture {
    fn send(&self, request: &Request) -> (u16, Value) {
        let response = self.api.handle(request, self.now, 1_700_000_000);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    fn get(&self, path: &str, token: &str) -> (u16, Value) {
        self.send(&request(Method::Get, path, HOST, Some(token), None))
    }

    fn post(&self, path: &str, token: &str, body: &str) -> (u16, Value) {
        self.send(&request(Method::Post, path, HOST, Some(token), Some(body)))
    }

    /// Pairs a phone through the API and returns its token.
    fn pair(&self) -> String {
        let code = self.store.begin_pairing(self.now).unwrap();
        let body = json!({ "code": code.digits, "name": "Test phone" }).to_string();
        let (status, answer) =
            self.send(&request(Method::Post, "/api/pair", HOST, None, Some(&body)));
        assert_eq!(status, 200, "{answer}");
        answer["token"].as_str().unwrap().to_owned()
    }
}

#[test]
fn only_permitted_hosts_on_the_listening_port_are_served() {
    let settings = Settings {
        allowed_hosts: vec!["Mac.tail1234.ts.net".into()],
        ..Settings::default()
    };
    for ok in [
        "127.0.0.1:7878",
        "localhost:7878",
        "LOCALHOST:7878",
        "192.168.1.5:7878",
        "100.101.102.103:7878",
        "[::1]:7878",
        "[fd7a:115c:a1e0::1]:7878",
        "mac.tail1234.ts.net:7878",
    ] {
        assert!(host_allowed(&settings, ok), "{ok}");
    }
    for bad in [
        "evil.example:7878",
        // A loopback literal is served on any port (`host_forward`); a name is not.
        "localhost",
        "localhost:80",
        "127.0.0.1:7878:1",
        "8.8.8.8:7878",
        "[::1",
        "[2001:db8::1]:7878",
        "",
        "127.0.0.1.evil.example:7878",
        "[::1]7878",
    ] {
        assert!(!host_allowed(&settings, bad), "{bad:?}");
    }
}

#[test]
fn a_wrong_host_gets_nothing_not_even_the_page() {
    let f = fixture(false);
    for path in ["/", "/api/overview", "/api/pair"] {
        let (status, body) = f.send(&request(Method::Get, path, "evil.example:7878", None, None));
        assert_eq!(
            (status, body["error"].as_str()),
            (403, Some("host")),
            "{path}"
        );
    }
    let missing = Request {
        body: Vec::new(),
        headers: Vec::new(),
        method: Method::Get,
        path: "/".into(),
        listener: crate::remote::http::Listener::Main,
        peer: None,
    };
    assert_eq!(f.send(&missing).0, 403);
}

#[test]
fn the_page_and_its_files_are_public_and_locked_down() {
    let f = fixture(false);
    for (path, kind) in [
        ("/", "text/html"),
        ("/app.js", "text/javascript"),
        ("/app.css", "text/css"),
        ("/tasks.js", "text/javascript"),
        ("/tasks.css", "text/css"),
        ("/manifest.webmanifest", "application/manifest+json"),
        ("/icon.svg", "image/svg+xml"),
        ("/icon-192.png", "image/png"),
        ("/icon-512.png", "image/png"),
    ] {
        let response = f
            .api
            .handle(&request(Method::Get, path, HOST, None, None), f.now, 0);
        assert_eq!(response.status, 200, "{path}");
        let header = |name: &str| {
            response
                .headers
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| value.as_str())
        };
        assert!(header("Content-Type").unwrap().starts_with(kind), "{path}");
        assert!(
            header("Content-Security-Policy")
                .unwrap()
                .contains("default-src 'none'")
        );
        assert_eq!(header("X-Content-Type-Options"), Some("nosniff"));
        assert!(!response.body.is_empty());
    }
    assert_eq!(
        f.send(&request(Method::Post, "/", HOST, None, Some("{}")))
            .0,
        405
    );
    assert_eq!(
        f.send(&request(Method::Get, "/secret", HOST, None, None)).0,
        404
    );
}

#[test]
fn every_api_call_but_pairing_needs_a_paired_phones_token() {
    let f = fixture(false);
    for path in ["/api/overview", "/api/queue", "/api/agents"] {
        let (status, body) = f.get(path, "nope");
        assert_eq!(
            (status, body["error"].as_str()),
            (401, Some("unauthorized")),
            "{path}"
        );
    }
    assert_eq!(
        f.send(&request(Method::Get, "/api/overview", HOST, None, None))
            .0,
        401
    );
    assert_eq!(f.post("/api/stop", "nope", "{}").0, 401);
    assert!(
        f.stub.calls.lock().unwrap().is_empty(),
        "nothing reached the app"
    );
    let token = f.pair();
    let (status, overview) = f.get("/api/overview", &token);
    assert_eq!(status, 200);
    assert_eq!(overview["company"], "Shop");
    assert_eq!(overview["device"], "Test phone");
    assert_eq!(overview["approve"], false);
    assert_eq!(f.get("/api/queue", &token).0, 200);
    assert_eq!(f.get("/api/agents", &token).0, 200);
    assert_eq!(f.get("/api/missing", &token).0, 404);
}

#[test]
fn state_changing_calls_need_json_and_the_custom_header() {
    let f = fixture(true);
    let token = f.pair();
    let mut bare = request(Method::Post, "/api/stop", HOST, Some(&token), Some("{}"));
    bare.headers.retain(|(name, _)| name != "x-ofa-remote");
    assert_eq!(f.send(&bare).0, 400);
    let mut form = request(Method::Post, "/api/stop", HOST, Some(&token), Some("{}"));
    form.headers.retain(|(name, _)| name != "content-type");
    form.headers.push((
        "content-type".into(),
        "application/x-www-form-urlencoded".into(),
    ));
    assert_eq!(f.send(&form).0, 400);
    assert!(f.stub.calls.lock().unwrap().is_empty());
    assert_eq!(f.post("/api/stop", &token, "{}").0, 200);
    assert_eq!(f.get("/api/stop", &token).0, 405);
    assert_eq!(f.post("/api/overview", &token, "{}").0, 405);
}

#[test]
fn approving_needs_the_setting_but_rejecting_and_stopping_do_not() {
    let f = fixture(false);
    let token = f.pair();
    let (status, body) = f.post("/api/decide", &token, r#"{"ids":[3],"approve":true}"#);
    assert_eq!(
        (status, body["error"].as_str()),
        (403, Some("approvals_disabled"))
    );
    assert!(f.stub.calls.lock().unwrap().is_empty());
    assert_eq!(
        f.post("/api/decide", &token, r#"{"ids":[3,3,2],"approve":false}"#)
            .0,
        200
    );
    assert_eq!(f.post("/api/stop", &token, "{}").0, 200);
    assert_eq!(
        *f.stub.calls.lock().unwrap(),
        vec!["decide [2, 3] false".to_owned(), "stop".to_owned()]
    );
    let allowed = fixture(true);
    let token = allowed.pair();
    assert_eq!(
        allowed
            .post("/api/decide", &token, r#"{"ids":[7],"approve":true}"#)
            .0,
        200
    );
    assert_eq!(allowed.get("/api/overview", &token).1["approve"], true);
}

#[test]
fn decisions_are_validated_before_the_app_hears_of_them() {
    let f = fixture(true);
    let token = f.pair();
    let many = format!(
        r#"{{"ids":{:?},"approve":false}}"#,
        (1..=51).collect::<Vec<i32>>()
    );
    for body in [
        "{}",
        r#"{"ids":[],"approve":false}"#,
        r#"{"ids":[1]}"#,
        r#"{"approve":true}"#,
        r#"{"ids":[0],"approve":false}"#,
        r#"{"ids":[-4],"approve":false}"#,
        r#"{"ids":["1"],"approve":false}"#,
        r#"{"ids":[1.5],"approve":false}"#,
        "[1]",
        "not json",
        &many,
    ] {
        let (status, _) = f.post("/api/decide", &token, body);
        assert_eq!(status, 400, "{body}");
    }
    assert!(f.stub.calls.lock().unwrap().is_empty());
}

#[test]
fn the_apps_failures_become_statuses() {
    let f = fixture(true);
    let token = f.pair();
    for (failure, status, code) in [
        (Failure::Busy, 503, "busy"),
        (Failure::Unavailable, 504, "unavailable"),
        (Failure::NotFound("gone".into()), 404, "not_found"),
        (Failure::Refused("No".repeat(300)), 409, "refused"),
    ] {
        *f.stub.failure.lock().unwrap() = Some(failure);
        let (got, body) = f.get("/api/queue", &token);
        assert_eq!((got, body["error"].as_str()), (status, Some(code)));
        assert!(body["message"].as_str().unwrap().chars().count() <= 200);
    }
}

#[test]
fn pairing_checks_the_code_and_a_wrong_phone_learns_nothing() {
    let f = fixture(false);
    let code = f.store.begin_pairing(f.now).unwrap();
    let wrong = if code.digits == "123456" {
        "654321"
    } else {
        "123456"
    };
    let (status, body) = f.send(&request(
        Method::Post,
        "/api/pair",
        HOST,
        None,
        Some(&json!({ "code": wrong, "name": "x" }).to_string()),
    ));
    assert_eq!((status, body["error"].as_str()), (401, Some("bad_code")));
    assert!(body.get("token").is_none());
    for body in [
        "{}",
        r#"{"code":5}"#,
        "[]",
        "",
        r#"{"code":"1234567890123"}"#,
    ] {
        let (status, _) = f.send(&request(Method::Post, "/api/pair", HOST, None, Some(body)));
        assert_eq!(status, 400, "{body:?}");
    }
    assert_eq!(
        f.send(&request(Method::Get, "/api/pair", HOST, None, None))
            .0,
        405
    );
    assert!(f.store.devices().is_empty());
}

#[test]
fn ten_failures_close_the_door_for_a_minute() {
    let f = fixture(false);
    let token = f.pair();
    for _ in 0..10 {
        assert_eq!(f.get("/api/overview", "bad").0, 401);
    }
    assert_eq!(
        f.get("/api/overview", &token).0,
        429,
        "even a good token waits"
    );
    let code = f.store.begin_pairing(f.now).unwrap();
    let body = json!({ "code": code.digits, "name": "x" }).to_string();
    assert_eq!(
        f.send(&request(Method::Post, "/api/pair", HOST, None, Some(&body)))
            .0,
        429
    );
    let later = f.now + Duration::from_secs(61);
    let response = f.api.handle(
        &request(Method::Get, "/api/overview", HOST, Some(&token), None),
        later,
        0,
    );
    assert_eq!(response.status, 200);
}

#[test]
fn failures_spread_over_more_than_a_minute_do_not_lock() {
    let f = fixture(false);
    for step in 0..12 {
        let at = f.now + Duration::from_secs(step * 10);
        let response = f.api.handle(
            &request(Method::Get, "/api/queue", HOST, Some("bad"), None),
            at,
            0,
        );
        assert_eq!(response.status, 401, "step {step}");
    }
}

#[test]
fn a_phone_can_forget_itself() {
    let f = fixture(false);
    let token = f.pair();
    let (status, body) = f.post("/api/unpair", &token, "{}");
    assert_eq!((status, body["unpaired"].as_bool()), (200, Some(true)));
    assert_eq!(f.get("/api/overview", &token).0, 401);
    assert!(f.store.devices().is_empty());
}

#[test]
fn the_peer_that_asked_is_noted_with_the_phone() {
    let f = fixture(false);
    let token = f.pair();
    let mut asked = request(Method::Get, "/api/overview", HOST, Some(&token), None);
    asked.peer = Some("192.168.1.77".parse().unwrap());
    assert_eq!(f.send(&asked).0, 200);
    let seen = f.store.presence()[0].seen.unwrap();
    assert_eq!(seen.peer, asked.peer);
    assert_eq!(seen.at, f.now);
}
