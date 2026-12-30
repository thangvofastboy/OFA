//! Remote confirms through `/api/control`: off unless the key, the kept
//! confirmation and the terminal secret are all there; a ticket names the
//! computer and the exact action, runs once, for its own device and command,
//! and runs nothing when the target changed.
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

pub(super) const SECRET: &str = "terminal-secret-0123456789";

pub(super) struct Phone {
    api: Api,
    now: Instant,
    pub(super) stub: Arc<Stub>,
    pub(super) token: String,
    _dir: tempfile::TempDir,
}

pub(super) fn settings(allow: bool, secret: bool) -> Settings {
    let text = if secret {
        format!("terminal_secret = \"{SECRET}\"")
    } else {
        String::new()
    };
    Settings {
        allow_remote_confirm: allow,
        enabled: true,
        terminal_secret: toml::from_str::<Settings>(&text).unwrap().terminal_secret,
        ..Settings::default()
    }
}

impl Phone {
    pub(super) fn new(settings: Settings, consent: bool) -> Self {
        let dir = tempfile::tempdir().unwrap();
        if consent {
            remote_confirm_consent::set_confirmed(dir.path(), true).unwrap();
        }
        let store = Arc::new(Store::open(Some(dir.path().to_owned())));
        let stub = Arc::new(Stub::default());
        let api = Api::new(settings, store.clone(), stub.clone());
        let now = Instant::now();
        let token = Self::pair(&api, &store, now, "Phone");
        Self {
            api,
            now,
            stub,
            token,
            _dir: dir,
        }
    }

    fn pair(api: &Api, store: &Store, now: Instant, name: &str) -> String {
        let code = store.begin_pairing(now).unwrap();
        let body = json!({ "code": code.digits, "name": name }).to_string();
        let paired = api.handle(
            &request(Method::Post, "/api/pair", HOST, None, Some(&body)),
            now,
            1_700_000_000,
        );
        let paired: Value = serde_json::from_slice(&paired.body).unwrap();
        paired["token"].as_str().unwrap().to_owned()
    }

    pub(super) fn send(&self, token: &str, body: &Value, secret: Option<&str>) -> (u16, Value) {
        let mut request = request(
            Method::Post,
            "/api/control",
            HOST,
            Some(token),
            Some(&body.to_string()),
        );
        if let Some(secret) = secret {
            request
                .headers
                .push(("x-ofa-terminal-secret".to_owned(), secret.to_owned()));
        }
        let response: Response = self.api.handle(&request, self.now, 1_700_000_000);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    pub(super) fn quit(&self, ticket: Option<&str>) -> (u16, Value) {
        let body = match ticket {
            Some(ticket) => json!({ "args": ["app", "quit"], "ticket": ticket }),
            None => json!({ "args": ["app", "quit"] }),
        };
        self.send(&self.token, &body, Some(SECRET))
    }

    fn ran(&self) -> Vec<String> {
        self.stub.confirmed.lock().unwrap().clone()
    }
}

pub(super) fn ticket(answer: &(u16, Value)) -> String {
    assert_eq!(answer.0, 428, "{answer:?}");
    assert_eq!(answer.1["error"], "confirm_required");
    answer.1["ticket"].as_str().unwrap().to_owned()
}

#[test]
fn without_the_key_the_consent_or_the_secret_it_confirms_on_the_computer() {
    for (settings, consent) in [
        (settings(false, true), true),
        (settings(true, true), false),
        (settings(true, false), true),
    ] {
        let phone = Phone::new(settings, consent);
        let answer = phone.quit(None);
        assert_eq!(
            (answer.0, answer.1["error"].as_str()),
            (403, Some("confirm_on_computer"))
        );
        assert!(phone.quit(Some("0".repeat(32).as_str())).0 == 403);
        assert!(phone.ran().is_empty());
    }
}

#[test]
fn a_ticket_names_the_computer_and_the_action_and_runs_once() {
    let phone = Phone::new(settings(true, true), true);
    let asked = phone.quit(None);
    let id = ticket(&asked);
    let text = asked.1["text"].as_str().unwrap();
    assert!(text.starts_with("On "), "{text}");
    assert!(
        text.ends_with("Quit OFA") && !text.chars().any(char::is_control),
        "control characters are replaced and trimmed: {text:?}"
    );
    assert_eq!(asked.1["expires_in"], 60);
    assert!(phone.ran().is_empty(), "asking runs nothing");
    let ran = phone.quit(Some(&id));
    assert_eq!(ran, (202, json!({ "started": id, "ran": true })));
    assert_eq!(phone.ran(), vec!["Phone".to_owned()]);
    let again = phone.quit(Some(&id));
    assert_eq!(
        (again.0, again.1["error"].as_str()),
        (409, Some("ticket_expired"))
    );
    assert_eq!(again.1["ran"], false);
    assert_eq!(phone.ran().len(), 1);
}

#[test]
fn the_secret_is_checked_again_at_the_redeem() {
    let phone = Phone::new(settings(true, true), true);
    let id = ticket(&phone.quit(None));
    let body = json!({ "args": ["app", "quit"], "ticket": id });
    let wrong = phone.send(&phone.token, &body, Some("wrong-secret-0123456789"));
    assert_eq!(
        (wrong.0, wrong.1["error"].as_str()),
        (403, Some("terminal_secret"))
    );
    let none = phone.send(&phone.token, &body, None);
    assert_eq!(none.0, 403);
    assert!(phone.ran().is_empty());
    // The refusals did not spend it.
    assert_eq!(phone.quit(Some(&id)).0, 202);
}

#[test]
fn a_ticket_is_for_its_own_device_and_command() {
    let phone = Phone::new(settings(true, true), true);
    let id = ticket(&phone.quit(None));
    let detach = json!({ "args": ["window", "detach"], "ticket": id });
    let other = phone.send(&phone.token, &detach, Some(SECRET));
    assert_eq!(other.0, 409, "{other:?}");
    assert_eq!(other.1["ran"], false);
    // Spent by the wrong command.
    assert_eq!(phone.quit(Some(&id)).1["error"], "ticket_expired");
    let status = phone.send(
        &phone.token,
        &json!({ "args": ["status"], "ticket": "x" }),
        Some(SECRET),
    );
    assert_eq!(status.0, 400);
    assert!(phone.ran().is_empty());
}

#[test]
fn a_changed_target_spends_the_ticket_and_runs_nothing() {
    let phone = Phone::new(settings(true, true), true);
    let id = ticket(&phone.quit(None));
    *phone.stub.confirm_next.lock().unwrap() =
        Some(Err(crate::remote::confirmed::Unconfirmable::Changed));
    let changed = phone.quit(Some(&id));
    assert_eq!(
        (
            changed.0,
            changed.1["error"].as_str(),
            changed.1["ran"].as_bool()
        ),
        (409, Some("target_changed"), Some(false))
    );
    assert_eq!(phone.quit(Some(&id)).1["error"], "ticket_expired");
    assert!(phone.ran().is_empty());
}

#[test]
fn actions_not_yet_confirmable_on_a_device_stay_on_the_computer() {
    let phone = Phone::new(settings(true, true), true);
    let answer = phone.send(
        &phone.token,
        &json!({ "args": ["window", "detach"] }),
        Some(SECRET),
    );
    assert_eq!(answer.1["error"], "confirm_on_computer");
}

#[test]
fn unpairing_drops_the_devices_tickets() {
    let phone = Phone::new(settings(true, true), true);
    let id = ticket(&phone.quit(None));
    let unpaired = phone.api.handle(
        &request(
            Method::Post,
            "/api/unpair",
            HOST,
            Some(&phone.token),
            Some("{}"),
        ),
        phone.now,
        1_700_000_000,
    );
    assert_eq!(unpaired.status, 200);
    assert_eq!(phone.quit(Some(&id)).0, 401);
    assert!(phone.ran().is_empty());
}

#[test]
fn a_config_edit_alone_clears_rather_than_grants_the_consent() {
    let dir = tempfile::tempdir().unwrap();
    assert!(!remote_confirm_consent::reconcile(
        &settings(true, true),
        dir.path()
    ));
    remote_confirm_consent::set_confirmed(dir.path(), true).unwrap();
    assert!(remote_confirm_consent::reconcile(
        &settings(true, true),
        dir.path()
    ));
    assert!(!remote_confirm_consent::reconcile(
        &settings(true, false),
        dir.path()
    ));
    assert!(
        !remote_confirm_consent::confirmed(dir.path()),
        "an unset secret clears it"
    );
    remote_confirm_consent::set_confirmed(dir.path(), true).unwrap();
    assert!(!remote_confirm_consent::reconcile(
        &settings(false, true),
        dir.path()
    ));
    assert!(
        !remote_confirm_consent::confirmed(dir.path()),
        "a turn-off clears it"
    );
}

#[test]
fn redeem_outcome_is_recorded_in_notifications_without_secrets() {
    let phone = Phone::new(settings(true, true), true);
    let id = ticket(&phone.quit(None));
    let done = phone.quit(Some(&id));
    assert_eq!(done.0, 202);
    assert_eq!(done.1["ran"], true);

    let feed = phone.api.handle(
        &request(
            Method::Get,
            "/api/notifications",
            HOST,
            Some(&phone.token),
            None,
        ),
        phone.now,
        1_700_000_000,
    );
    assert_eq!(feed.status, 200);
    let text = String::from_utf8_lossy(&feed.body);
    assert!(text.contains("remote_confirm"));
    assert!(text.contains("quit"));
    assert!(text.contains("ran"));
    assert!(!text.contains(SECRET));
    assert!(!text.contains(&id));
}
