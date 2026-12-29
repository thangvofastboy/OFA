//! P4.C relayed commands: companies, budget, digest, routines, orchestrator,
//! timeline, cost, gates, review verdict, fan-out, and agent messages.
use super::api::{HOST, Stub, request};
use crate::remote::{
    api::Api,
    config::Settings,
    devices::Store,
    http::{Method, Response},
};
use serde_json::{Value, json};
use std::{sync::Arc, time::Instant};

struct Phone {
    api: Api,
    now: Instant,
    stub: Arc<Stub>,
    token: String,
    #[cfg(target_os = "linux")]
    login: Option<crate::remote::headless::Login>,
    _dir: tempfile::TempDir,
}

impl Phone {
    fn new(allow_terminal: bool) -> Self {
        Self::build(allow_terminal, None)
    }

    #[cfg(target_os = "linux")]
    fn with_login(allow_terminal: bool, state: crate::remote::headless::LoginState) -> Self {
        Self::build(
            allow_terminal,
            Some(crate::remote::headless::Login::fixed(state)),
        )
    }

    fn build(
        allow_terminal: bool,
        #[cfg(target_os = "linux")] login: Option<crate::remote::headless::Login>,
        #[cfg(not(target_os = "linux"))] _login: Option<()>,
    ) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(Some(dir.path().to_owned())));
        let stub = Arc::new(Stub::default());
        let settings = Settings {
            enabled: true,
            allow_terminal,
            ..Settings::default()
        };
        let api = Api::new(settings, store.clone(), stub.clone());
        #[cfg(target_os = "linux")]
        let api = api.waiting_on(login.clone());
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
            #[cfg(target_os = "linux")]
            login,
            _dir: dir,
        }
    }

    fn raw(&self, body: &str) -> Response {
        let request = request(
            Method::Post,
            "/api/control",
            HOST,
            Some(&self.token),
            Some(body),
        );
        self.api.handle(&request, self.now, 1_700_000_000)
    }

    fn run(&self, words: &[&str]) -> (u16, Value) {
        let response = self.raw(&json!({ "args": words }).to_string());
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    fn ran(&self) -> usize {
        self.stub.controls.lock().unwrap().len()
    }
}

fn refused(answer: &(u16, Value), code: &str) -> bool {
    answer.0 == 403 && answer.1["error"] == code
}

#[test]
fn p4c_reads_and_acts_run_without_terminal_gate() {
    let phone = Phone::new(false);
    let commands: &[&[&str]] = &[
        &["company", "list"],
        &["company", "show"],
        &["company", "templates"],
        &["company", "use", "acme"],
        &["org", "list"],
        &["budget"],
        &["digest"],
        &["persona", "list"],
        &["persona", "show", "reviewer"],
        &["routine", "list"],
        &["cost"],
        &["timeline", "r1"],
        &["gate", "status", "--run", "r1"],
        &["message", "log"],
        &["message", "revoke"],
        &["orchestrator", "open"],
    ];
    for words in commands {
        let answer = phone.run(words);
        assert_eq!(answer.0, 200, "{words:?}: {answer:?}");
    }
    assert_eq!(phone.ran(), commands.len());
}

#[test]
fn p4c_terminal_commands_require_terminal_gate() {
    let commands: &[&[&str]] = &[
        &["routine", "run", "nightly"],
        &["gate", "run", "checks", "--run", "r1"],
        &["retry", "r1"],
        &["fan-out", "--agent", "claude:2", "ship it"],
        &["company", "generate", "my team"],
        &["message", "send", "--to", "3", "hello"],
    ];
    let off = Phone::new(false);
    for words in commands {
        let answer = off.run(words);
        assert!(
            refused(&answer, "terminal_disabled"),
            "{words:?}: {answer:?}"
        );
    }
    assert_eq!(off.ran(), 0);

    let on = Phone::new(true);
    for words in commands {
        let answer = on.run(words);
        assert_eq!(answer.0, 200, "{words:?}: {answer:?}");
    }
    assert_eq!(on.ran(), commands.len());
}

#[test]
fn p4c_repo_checks_enforce_open_checkout() {
    let phone = Phone::new(true);
    for words in [
        &["orchestrator", "items"][..],
        &["review", "verdict", "approve", "--run", "r1"][..],
    ] {
        let answer = phone.run(words);
        assert!(refused(&answer, "needs_repo"), "{words:?}: {answer:?}");
    }
    assert_eq!(phone.ran(), 0);

    let checkout = tempfile::tempdir().unwrap();
    std::fs::create_dir(checkout.path().join(".git")).unwrap();
    std::fs::create_dir(checkout.path().join("src")).unwrap();
    let repo = checkout.path().to_str().unwrap();

    let with_repo: Vec<Vec<&str>> = vec![
        vec!["orchestrator", "items", "--repo", repo],
        vec![
            "review", "verdict", "approve", "--run", "r1", "--repo", repo,
        ],
        vec!["gate", "status", "--run", "r1", "--repo", repo],
        vec!["timeline", "r1", "--repo", repo],
        vec!["cost", "--repo", repo],
        vec!["retry", "r1", "--repo", repo],
    ];
    for words in &with_repo {
        let answer = phone.run(words);
        assert!(
            refused(&answer, "not_open_checkout"),
            "{words:?}: {answer:?}"
        );
    }
    assert_eq!(phone.ran(), 0);

    phone
        .stub
        .open
        .lock()
        .unwrap()
        .push(checkout.path().join("src"));
    let expected = checkout.path().canonicalize().unwrap();
    for words in &with_repo {
        let answer = phone.run(words);
        assert_eq!(answer.0, 200, "{words:?}: {answer:?}");
    }
    let controls = phone.stub.controls.lock().unwrap();
    assert_eq!(controls.len(), with_repo.len());
    for relayed in controls.iter() {
        assert_eq!(relayed.base_dir.as_deref(), Some(expected.as_path()));
    }
}

#[cfg(target_os = "linux")]
#[test]
fn computer_confirm_waits_before_login() {
    use crate::remote::headless::LoginState;

    let phone = Phone::with_login(true, LoginState::LoggedIn);
    phone
        .login
        .as_ref()
        .unwrap()
        .set(LoginState::WaitingForLogin);
    for words in [&["pr", "merge"][..], &["teleport", "--to", "myhost"][..]] {
        let answer = phone.run(words);
        assert_eq!(answer.0, 503, "{words:?}: {answer:?}");
        assert_eq!(
            answer.1["error"], "waiting_for_login",
            "{words:?}: {answer:?}"
        );
    }
    assert_eq!(phone.ran(), 0);

    phone.login.as_ref().unwrap().set(LoginState::LoggedIn);
    for words in [&["pr", "merge"][..], &["teleport", "--to", "myhost"][..]] {
        let answer = phone.run(words);
        assert!(
            refused(&answer, "confirm_on_computer"),
            "{words:?}: {answer:?}"
        );
    }
    assert_eq!(phone.ran(), 0);
}
