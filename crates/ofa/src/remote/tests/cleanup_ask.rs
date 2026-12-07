//! `POST /api/cleanup/ask`: the flag that gates it, what reaches the app, and
//! that the app only opens the Clean up drawer and removes nothing.
use super::api::{HOST, Stub, request};
use crate::remote::{
    api::{Api, Failure},
    config::{PhoneCleanup, Settings},
    desk,
    devices::Store,
    http::{Method, Request},
};
use crate::{cleanup::State, pull_request::Origin, sidebar::layout_tests::fixture_window};
use serde_json::{Value, json};
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

const PATH: &str = "/api/cleanup/ask";

struct Phone {
    api: Api,
    now: Instant,
    stub: Arc<Stub>,
    token: String,
    _dir: tempfile::TempDir,
}

fn phone(phone_cleanup: PhoneCleanup) -> Phone {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let stub = Arc::new(Stub::default());
    let settings = Settings {
        phone_cleanup,
        ..Settings::default()
    };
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
    Phone {
        api,
        now,
        stub,
        token: paired["token"].as_str().unwrap().to_owned(),
        _dir: dir,
    }
}

impl Phone {
    fn send(&self, request: &Request) -> (u16, Value) {
        let response = self.api.handle(request, self.now, 1_700_000_000);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    fn ask_at(&self, now: Instant) -> (u16, Value) {
        let request = request(Method::Post, PATH, HOST, Some(&self.token), Some("{}"));
        let response = self.api.handle(&request, now, 1_700_000_000);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    fn ask(&self) -> (u16, Value) {
        self.send(&request(
            Method::Post,
            PATH,
            HOST,
            Some(&self.token),
            Some("{}"),
        ))
    }

    fn asked(&self) -> usize {
        self.stub
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|call| *call == "ask_cleanup")
            .count()
    }
}

#[test]
fn with_the_flag_off_the_ask_is_refused_before_it_reaches_the_app() {
    let phone = phone(PhoneCleanup::Off);
    let (status, body) = phone.ask();
    assert_eq!(
        (status, body["error"].as_str()),
        (403, Some("cleanup_disabled"))
    );
    assert_eq!(phone.asked(), 0);
}

#[test]
fn with_the_flag_on_the_ask_reaches_the_app_once_and_answers_asked() {
    for mode in [PhoneCleanup::Ask, PhoneCleanup::ConfirmOnPhone] {
        let phone = phone(mode);
        let (status, body) = phone.ask();
        assert_eq!((status, body), (200, json!({ "asked": true })), "{mode:?}");
        assert_eq!(phone.asked(), 1, "{mode:?}");
    }
}

#[test]
fn a_second_ask_within_thirty_seconds_is_turned_away_and_one_after_is_served() {
    let phone = phone(PhoneCleanup::Ask);
    let start = phone.now;
    assert_eq!(phone.ask_at(start).0, 200);
    let (status, body) = phone.ask_at(start + Duration::from_secs(29));
    assert_eq!((status, body["error"].as_str()), (429, Some("too_soon")));
    assert_eq!(phone.asked(), 1);
    assert_eq!(phone.ask_at(start + Duration::from_secs(30)).0, 200);
    assert_eq!(phone.asked(), 2);
}

#[test]
fn a_flag_off_ask_does_not_start_the_cooldown() {
    let off = phone(PhoneCleanup::Off);
    assert_eq!(off.ask_at(off.now).0, 403);
    assert_eq!(off.ask_at(off.now).0, 403);
}

#[test]
fn the_ask_needs_a_paired_phone_and_the_post_guards() {
    let phone = phone(PhoneCleanup::Ask);
    let unpaired = request(Method::Post, PATH, HOST, Some("wrong"), Some("{}"));
    assert_eq!(phone.send(&unpaired).0, 401);
    let anonymous = request(Method::Post, PATH, HOST, None, Some("{}"));
    assert_eq!(phone.send(&anonymous).0, 401);
    let mut forged = request(Method::Post, PATH, HOST, Some(&phone.token), Some("{}"));
    forged.headers.retain(|(name, _)| name != "x-ofa-remote");
    assert_eq!(phone.send(&forged).0, 400);
    let get = request(Method::Get, PATH, HOST, Some(&phone.token), None);
    assert_eq!(phone.send(&get).0, 405);
    assert_eq!(phone.asked(), 0);
}

#[test]
fn a_refusal_from_the_app_is_passed_on_and_not_an_asked() {
    let phone = phone(PhoneCleanup::Ask);
    *phone.stub.failure.lock().unwrap() = Some(Failure::Refused("not local".into()));
    let (status, body) = phone.ask();
    assert_eq!((status, body["error"].as_str()), (409, Some("refused")));
    assert!(body.get("asked").is_none());
}

#[test]
fn the_overview_tells_the_phone_whether_it_may_ask() {
    for (mode, allowed) in [
        (PhoneCleanup::Off, false),
        (PhoneCleanup::Ask, true),
        (PhoneCleanup::ConfirmOnPhone, true),
    ] {
        let phone = phone(mode);
        let (status, body) = phone.send(&request(
            Method::Get,
            "/api/overview",
            HOST,
            Some(&phone.token),
            None,
        ));
        assert_eq!(status, 200);
        assert_eq!(body["cleanup_request"], json!(allowed));
    }
}

fn window(
    cx: &mut gpui::TestAppContext,
    local: bool,
) -> (
    gpui::Entity<crate::HerdrWindow>,
    &mut gpui::VisualTestContext,
) {
    let (view, cx) = cx.add_window_view(fixture_window);
    cx.update(|_, cx| {
        view.update(cx, |view, _| {
            view.live.local_daemon_peer = local;
            // No snapshot: the drawer opens on a failure, with no scan of this machine.
            view.live.snapshot = None;
        })
    });
    (view, cx)
}

fn ask(
    view: &gpui::Entity<crate::HerdrWindow>,
    cx: &mut gpui::VisualTestContext,
) -> Result<Value, Failure> {
    cx.update(|window, cx| view.update(cx, |view, cx| desk::open_cleanup(view, window, cx)))
}

#[gpui::test]
fn a_window_that_is_not_this_computers_session_is_refused_and_opens_nothing(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = window(cx, false);
    assert!(view.read_with(cx, |view, _| view.pr_origin() != Some(Origin::Local)));
    assert!(matches!(ask(&view, cx), Err(Failure::Refused(_))));
    let state = view.read_with(cx, |view, _| view.control_cleanup_state());
    assert_eq!(state, State::Closed);
}

#[gpui::test]
fn on_this_computer_the_ask_opens_the_drawer_and_a_repeat_leaves_it_alone(
    cx: &mut gpui::TestAppContext,
) {
    let (view, cx) = window(cx, true);
    assert!(view.read_with(cx, |view, _| view.pr_origin() == Some(Origin::Local)));
    assert_eq!(
        ask(&view, cx).unwrap(),
        json!({ "asked": true, "already_open": false })
    );
    let opened = view.read_with(cx, |view, _| view.control_cleanup_state());
    // Opened, and nothing was removed: no removal runs and none is recorded.
    assert!(
        matches!(&opened, State::Failed { .. } | State::Scanning { .. }),
        "{opened:?}"
    );
    // A second ask is the same single pending request: the drawer stays as it is.
    assert_eq!(
        ask(&view, cx).unwrap(),
        json!({ "asked": true, "already_open": true })
    );
    let again = view.read_with(cx, |view, _| view.control_cleanup_state());
    assert_eq!(again, opened);
}
