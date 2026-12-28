//! Remote actions made before login are kept, bounded and without what they
//! carried, then summed up once for the first window after login.
use super::api::{HOST, Stub, request};
use super::notices::TEST_LOCK;
use crate::remote::{
    api::Api,
    config::Settings,
    devices::Store,
    headless::{Login, LoginState},
    http::{Listener, Method},
    prelogin_history::{Action, Entry, History, MAX_ENTRIES, SHOWN, summary},
};
use serde_json::{Value, json};
use std::{
    sync::{Arc, PoisonError},
    time::Instant,
};

fn entry(action: Action) -> Entry {
    Entry {
        action,
        at: chrono::Utc::now(),
        device: Some("Pixel".to_owned()),
        status: Some(200),
    }
}

#[test]
fn the_history_keeps_the_newest_entries_and_empties_when_taken() {
    let history = History::default();
    for _ in 0..MAX_ENTRIES + 3 {
        history.record(entry(Action::Pair));
    }
    history.record(entry(Action::Command("tab")));
    let taken = history.take();
    assert_eq!(taken.len(), MAX_ENTRIES);
    assert_eq!(
        taken.last().map(|entry| &entry.action),
        Some(&Action::Command("tab"))
    );
    assert!(history.take().is_empty());
}

#[test]
fn the_summary_lists_the_newest_and_counts_the_rest() {
    assert_eq!(summary(&[]), None);
    let entries: Vec<Entry> = (0..SHOWN + 2)
        .map(|_| {
            entry(Action::Route {
                method: Method::Post,
                path: "/api/terminal/input",
            })
        })
        .collect();
    let text = summary(&entries).unwrap();
    assert!(text.starts_with(&format!("{} ", SHOWN + 2)), "{text}");
    assert_eq!(text.matches("/api/terminal/input").count(), SHOWN, "{text}");
    assert!(text.contains("2"), "{text}");
}

struct Phone {
    api: Api,
    login: Login,
    now: Instant,
    store: Arc<Store>,
    token: String,
    _dir: tempfile::TempDir,
}

impl Phone {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let store = Arc::new(Store::open(Some(dir.path().to_owned())));
        let settings = Settings {
            allow_terminal: true,
            ..Settings::default()
        };
        let login = Login::fixed(LoginState::LoggedIn);
        let api = Api::new(settings, store.clone(), Arc::new(Stub::default()))
            .waiting_on(Some(login.clone()));
        let now = Instant::now();
        let code = store.begin_pairing(now).unwrap();
        let body = json!({ "code": code.digits, "name": "Pixel" }).to_string();
        let paired = api.handle(
            &request(Method::Post, "/api/pair", HOST, None, Some(&body)),
            now,
            1_700_000_000,
        );
        let paired: Value = serde_json::from_slice(&paired.body).unwrap();
        Self {
            api,
            login,
            now,
            store,
            token: paired["token"].as_str().unwrap().to_owned(),
            _dir: dir,
        }
    }

    fn post(&self, path: &str, body: &str) -> u16 {
        let request = request(Method::Post, path, HOST, Some(&self.token), Some(body));
        self.api.handle(&request, self.now, 1_700_000_000).status
    }
}

#[test]
fn writes_before_login_are_kept_without_what_they_carried() {
    let _guard = TEST_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let phone = Phone::new();
    // Logged in: nothing is kept, the screen pairing included.
    assert!(phone.login.history().take().is_empty());
    let _ = phone.post("/api/terminal/input", r#"{"text": "secret words"}"#);
    assert!(phone.login.history().take().is_empty());

    phone.login.set(LoginState::WaitingForLogin);
    let typed = phone.post("/api/terminal/input", r#"{"text": "secret words"}"#);
    let tab = phone.post("/api/command", r#"{"command": "tab"}"#);
    let palette = phone.post("/api/command", r#"{"command": "palette"}"#);
    let _ = phone.post("/api/nowhere", "{}");
    let screen = phone.store.begin_pairing(phone.now).unwrap();
    let mut pair = request(
        Method::Post,
        "/api/pair",
        HOST,
        None,
        Some(&json!({ "code": screen.digits, "name": "Other" }).to_string()),
    );
    pair.listener = Listener::Peer;
    let paired = phone.api.handle(&pair, phone.now, 1_700_000_000).status;
    phone
        .login
        .record_code_issued(Some("192.0.2.4".parse().unwrap()));

    let kept = phone.login.history().take();
    let actions: Vec<(&Action, Option<&str>, Option<u16>)> = kept
        .iter()
        .map(|entry| (&entry.action, entry.device.as_deref(), entry.status))
        .collect();
    assert_eq!(
        actions,
        [
            (
                &Action::Route {
                    method: Method::Post,
                    path: "/api/terminal/input"
                },
                Some("Pixel"),
                Some(typed)
            ),
            (&Action::Command("tab"), Some("Pixel"), Some(tab)),
            (&Action::Command("palette"), Some("Pixel"), Some(palette)),
            (&Action::Pair, Some("Other"), Some(paired)),
            (
                &Action::PairCodeIssued {
                    reported: Some("192.0.2.4".parse().unwrap())
                },
                None,
                None
            ),
        ]
    );
    assert_eq!(palette, 503);
    assert_eq!(paired, 401);
    let text = format!("{kept:?}");
    assert!(!text.contains("secret"), "{text}");
    assert!(!text.contains(&screen.digits), "{text}");

    // After login, nothing more is kept.
    phone.login.set(LoginState::LoggedIn);
    let _ = phone.post("/api/command", r#"{"command": "tab"}"#);
    phone.login.record_code_issued(None);
    assert!(phone.login.history().take().is_empty());
}
