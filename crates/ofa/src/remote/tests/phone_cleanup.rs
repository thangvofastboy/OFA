//! `/api/cleanup`, `/open`, `/remove` and `/cancel`: the setting and the
//! secret that gate them, the bounds of a pick, the cooldowns, the codes a
//! refusal becomes, and the hand-off to the window on the UI thread.
use super::api::{HOST, Stub, request};
use super::terminal::{KEY, LAN, with_key};
use crate::cleanup::{PhoneRefusal, PhoneRequest, ScanRef};
use crate::remote::{
    api::{Api, Failure},
    cleanup::{cancel_in_window, read_window, remove_in_window, window_by_id},
    config::{PhoneCleanup, Settings},
    devices::Store,
    http::{MAX_BODY, Method, Request},
};
use crate::sidebar::layout_tests::fixture_window;
use serde_json::{Value, json};
use std::{
    net::IpAddr,
    sync::Arc,
    time::{Duration, Instant},
};

const VIEW: &str = "/api/cleanup";
const OPEN: &str = "/api/cleanup/open";
const REMOVE: &str = "/api/cleanup/remove";
const CANCEL: &str = "/api/cleanup/cancel";
const PICK: &str = r#"{ "scan": 4, "window": "9", "ids": [7, 2] }"#;

struct Phone {
    api: Api,
    now: Instant,
    stub: Arc<Stub>,
    token: String,
    _dir: tempfile::TempDir,
}

fn mode(phone_cleanup: PhoneCleanup) -> Settings {
    Settings {
        phone_cleanup,
        ..Settings::default()
    }
}

/// `confirm_on_phone` on `bind` with a secret key, and the terminal off: the
/// key alone gates a clean up.
fn keyed(bind: IpAddr) -> Settings {
    let settings = Settings::parse(&format!(
        "enabled = true\nbind = \"{bind}\"\nterminal_secret = \"{KEY}\"\nphone_cleanup = \"confirm_on_phone\""
    ))
    .unwrap();
    assert!(!settings.allow_terminal);
    settings
}

fn phone(settings: Settings) -> Phone {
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
    Phone {
        api,
        now,
        stub,
        token: paired["token"].as_str().unwrap().to_owned(),
        _dir: dir,
    }
}

impl Phone {
    fn send_at(&self, request: &Request, now: Instant) -> (u16, Value) {
        let response = self.api.handle(request, now, 1_700_000_000);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    fn send(&self, request: &Request) -> (u16, Value) {
        self.send_at(request, self.now)
    }

    fn get(&self) -> Request {
        request(Method::Get, VIEW, HOST, Some(&self.token), None)
    }

    fn post(&self, path: &str, body: &str) -> Request {
        request(Method::Post, path, HOST, Some(&self.token), Some(body))
    }

    fn calls(&self) -> Vec<String> {
        self.stub.calls.lock().unwrap().clone()
    }

    fn refuse_next(&self, refusal: PhoneRefusal) {
        *self.stub.refusal.lock().unwrap() = Some(refusal);
    }
}

fn code(answer: &(u16, Value)) -> (u16, Option<&str>) {
    (answer.0, answer.1["error"].as_str())
}

#[test]
fn off_and_ask_answer_only_the_setting_without_the_app_or_the_secret() {
    for (settings, word) in [
        (mode(PhoneCleanup::Off), "off"),
        (mode(PhoneCleanup::Ask), "ask"),
        (
            Settings {
                phone_cleanup: PhoneCleanup::Ask,
                ..keyed(LAN)
            },
            "ask",
        ),
    ] {
        let phone = phone(settings);
        let (status, body) = phone.send(&phone.get());
        assert_eq!((status, body), (200, json!({ "setting": word })));
        assert!(phone.calls().is_empty());
    }
}

#[test]
fn confirm_on_phone_reads_the_drawer_and_never_opens_it() {
    let phone = phone(mode(PhoneCleanup::ConfirmOnPhone));
    let (status, body) = phone.send(&phone.get());
    assert_eq!(status, 200);
    assert_eq!(body["setting"], "confirm_on_phone");
    assert_eq!(body["scan"], json!({ "id": 4, "window": "9" }));
    // The SSH device the drawer scanned reaches the phone as it is.
    assert_eq!(body["host"], "user@b");
    // The phase only: a report's whole scan stays on the computer.
    assert_eq!(body["state"], json!({ "state": "report" }));
    assert_eq!(phone.calls(), ["cleanup_view"]);
}

#[test]
fn the_drawers_lines_need_the_secret_off_a_tailnet() {
    let phone = phone(keyed(LAN));
    // A missing key is the phone asking for one: refused, not counted.
    for _ in 0..12 {
        assert_eq!(
            code(&phone.send(&phone.get())),
            (403, Some("terminal_secret"))
        );
    }
    let wrong = phone.send(&with_key(phone.get(), "wrong-wrong-wrong-x"));
    assert_eq!(code(&wrong), (403, Some("terminal_secret")));
    assert!(phone.calls().is_empty());
    let (status, body) = phone.send(&with_key(phone.get(), KEY));
    assert_eq!(
        (status, &body["setting"]),
        (200, &json!("confirm_on_phone"))
    );
}

#[test]
fn a_local_network_without_a_secret_serves_no_lines_and_no_removal() {
    let settings = Settings {
        bind: LAN,
        ..mode(PhoneCleanup::ConfirmOnPhone)
    };
    let phone = phone(settings);
    assert_eq!(
        code(&phone.send(&phone.get())),
        (403, Some("terminal_network"))
    );
    for path in [REMOVE, CANCEL] {
        let answer = phone.send(&phone.post(path, PICK));
        assert_eq!(code(&answer), (403, Some("terminal_network")), "{path}");
    }
    assert!(phone.calls().is_empty());
}

#[test]
fn a_removal_or_cancel_without_the_key_asks_for_it_and_reaches_nothing() {
    let phone = phone(keyed(LAN));
    for path in [REMOVE, CANCEL] {
        let missing = phone.send(&phone.post(path, PICK));
        assert_eq!(code(&missing), (403, Some("terminal_secret")), "{path}");
        let wrong = phone.send(&with_key(phone.post(path, PICK), "guess-guess-guess-1"));
        assert_eq!(code(&wrong), (403, Some("terminal_secret")), "{path}");
    }
    assert!(phone.calls().is_empty());
    assert_eq!(phone.send(&with_key(phone.post(CANCEL, PICK), KEY)).0, 200);
}

#[test]
fn wrong_secret_keys_on_a_removal_or_cancel_lock_the_api_out() {
    let phone = phone(keyed(LAN));
    for path in [REMOVE, CANCEL].repeat(5) {
        phone.send(&with_key(phone.post(path, PICK), "guess-guess-guess-1"));
    }
    let locked = phone.send(&with_key(phone.post(REMOVE, PICK), KEY));
    assert_eq!(code(&locked), (429, Some("locked")));
    assert!(phone.calls().is_empty());
}

#[test]
fn the_secret_alone_opens_a_removal_with_the_terminal_off() {
    let phone = phone(keyed(LAN));
    let (status, body) = phone.send(&with_key(phone.post(REMOVE, PICK), KEY));
    assert_eq!(
        (status, body),
        (202, json!({ "started": true, "starts_in": 10 }))
    );
}

#[test]
fn a_removal_or_cancel_needs_confirm_on_phone() {
    for setting in [PhoneCleanup::Off, PhoneCleanup::Ask] {
        let phone = phone(mode(setting));
        for (path, body) in [(REMOVE, PICK), (CANCEL, r#"{ "scan": 4, "window": "9" }"#)] {
            let answer = phone.send(&phone.post(path, body));
            assert_eq!(
                code(&answer),
                (403, Some("cleanup_disabled")),
                "{setting:?} {path}"
            );
        }
        assert!(phone.calls().is_empty(), "{setting:?}");
    }
}

#[test]
fn an_accepted_pick_reaches_the_window_with_the_phone_and_the_scan() {
    let phone = phone(mode(PhoneCleanup::ConfirmOnPhone));
    let (status, body) = phone.send(&phone.post(REMOVE, PICK));
    assert_eq!(
        (status, body),
        (202, json!({ "started": true, "starts_in": 10 }))
    );
    let sent = PhoneRequest {
        device: "Phone".to_owned(),
        ids: vec![7, 2],
        scan: ScanRef { id: 4, window: 9 },
    };
    assert_eq!(phone.calls(), [format!("cleanup_remove {sent:?}")]);
}

#[test]
fn a_malformed_pick_is_refused_before_the_window_and_takes_no_slot() {
    let phone = phone(mode(PhoneCleanup::ConfirmOnPhone));
    let too_many: Vec<usize> = (0..301).collect();
    let bodies = [
        "[]".to_owned(),
        r#"{ "window": "9", "ids": [1] }"#.to_owned(),
        r#"{ "scan": 4, "ids": [1] }"#.to_owned(),
        r#"{ "scan": 4, "window": 9, "ids": [1] }"#.to_owned(),
        r#"{ "scan": 4, "window": "nine", "ids": [1] }"#.to_owned(),
        r#"{ "scan": -4, "window": "9", "ids": [1] }"#.to_owned(),
        r#"{ "scan": 4, "window": "9" }"#.to_owned(),
        r#"{ "scan": 4, "window": "9", "ids": [] }"#.to_owned(),
        r#"{ "scan": 4, "window": "9", "ids": [-1] }"#.to_owned(),
        r#"{ "scan": 4, "window": "9", "ids": ["1"] }"#.to_owned(),
        json!({ "scan": 4, "window": "9", "ids": too_many }).to_string(),
        // Past the most a body may be.
        json!({ "scan": 4, "window": "9", "ids": [1], "pad": "x".repeat(MAX_BODY) }).to_string(),
    ];
    for body in &bodies {
        let answer = phone.send(&phone.post(REMOVE, body));
        assert_eq!(code(&answer), (400, Some("bad_request")), "{body}");
    }
    assert!(phone.calls().is_empty());
    let most: Vec<usize> = (0..300).collect();
    let body = json!({ "scan": 4, "window": "9", "ids": most }).to_string();
    assert_eq!(phone.send(&phone.post(REMOVE, &body)).0, 202);
}

#[test]
fn a_second_removal_within_thirty_seconds_is_turned_away() {
    let phone = phone(mode(PhoneCleanup::ConfirmOnPhone));
    let start = phone.now;
    assert_eq!(phone.send_at(&phone.post(REMOVE, PICK), start).0, 202);
    let soon = phone.send_at(&phone.post(REMOVE, PICK), start + Duration::from_secs(29));
    assert_eq!(code(&soon), (429, Some("too_soon")));
    let later = phone.send_at(&phone.post(REMOVE, PICK), start + Duration::from_secs(30));
    assert_eq!(later.0, 202);
    assert_eq!(phone.calls().len(), 2);
}

#[test]
fn a_refused_or_unanswered_removal_gives_its_slot_back() {
    let phone = phone(mode(PhoneCleanup::ConfirmOnPhone));
    phone.refuse_next(PhoneRefusal::Changed);
    assert_eq!(
        code(&phone.send(&phone.post(REMOVE, PICK))),
        (409, Some("changed"))
    );
    phone.refuse_next(PhoneRefusal::Busy);
    assert_eq!(
        code(&phone.send(&phone.post(REMOVE, PICK))),
        (409, Some("busy"))
    );
    *phone.stub.failure.lock().unwrap() = Some(Failure::Busy);
    assert_eq!(phone.send(&phone.post(REMOVE, PICK)).0, 503);
    // Each refusal gave the slot back, so the reviewed pick goes through now.
    assert_eq!(phone.send(&phone.post(REMOVE, PICK)).0, 202);
    assert_eq!(phone.calls().len(), 4);
}

#[test]
fn each_refusal_becomes_the_status_and_code_the_phone_reads() {
    let phone = phone(mode(PhoneCleanup::ConfirmOnPhone));
    let cases = [
        (PhoneRefusal::Busy, 409, "busy"),
        (PhoneRefusal::Changed, 409, "changed"),
        (
            PhoneRefusal::ComputerOnly("Docker".into()),
            403,
            "not_allowed",
        ),
        (PhoneRefusal::Empty, 400, "bad_request"),
        (PhoneRefusal::NotLocal, 409, "not_local"),
        (PhoneRefusal::NotStarted, 409, "busy"),
        (PhoneRefusal::SshDevice, 403, "ssh_device"),
        (PhoneRefusal::TooMany(301), 400, "bad_request"),
        (PhoneRefusal::Unknown(7), 403, "not_allowed"),
        (PhoneRefusal::Workspace("w".repeat(500)), 403, "not_allowed"),
    ];
    for (refusal, status, word) in cases {
        let message = refusal.to_string();
        phone.refuse_next(refusal);
        let (got, body) = phone.send(&phone.post(REMOVE, PICK));
        assert_eq!(
            (got, body["error"].as_str()),
            (status, Some(word)),
            "{message}"
        );
        let sent = body["message"].as_str().unwrap();
        assert!(
            message.starts_with(sent) && sent.chars().count() <= 200,
            "{sent}"
        );
    }
}

#[test]
fn a_cancel_names_its_scan_and_says_when_nothing_waits() {
    let phone = phone(mode(PhoneCleanup::ConfirmOnPhone));
    let body = r#"{ "scan": 4, "window": "9" }"#;
    let (status, answer) = phone.send(&phone.post(CANCEL, body));
    assert_eq!((status, answer), (200, json!({ "cancelled": true })));
    let scan = ScanRef { id: 4, window: 9 };
    assert_eq!(phone.calls(), [format!("cleanup_cancel {scan:?}")]);
    phone.refuse_next(PhoneRefusal::NothingPending);
    let gone = phone.send(&phone.post(CANCEL, body));
    assert_eq!(code(&gone), (409, Some("nothing_pending")));
    for bad in ["{}", r#"{ "scan": 4, "window": "x" }"#, r#"{ "scan": 4 }"#] {
        assert_eq!(
            code(&phone.send(&phone.post(CANCEL, bad))),
            (400, Some("bad_request"))
        );
    }
    assert_eq!(phone.calls().len(), 2);
}

#[test]
fn open_follows_the_asks_rules_and_shares_its_cooldown() {
    let off = phone(mode(PhoneCleanup::Off));
    assert_eq!(
        code(&off.send(&off.post(OPEN, "{}"))),
        (403, Some("cleanup_disabled"))
    );
    let phone = phone(mode(PhoneCleanup::ConfirmOnPhone));
    let (status, body) = phone.send(&phone.post(OPEN, "{}"));
    assert_eq!((status, body), (200, json!({ "asked": true })));
    let ask = phone.send(&phone.post("/api/cleanup/ask", "{}"));
    assert_eq!(code(&ask), (429, Some("too_soon")));
    assert_eq!(phone.calls(), ["ask_cleanup"]);
}

#[test]
fn opening_a_drawer_already_open_takes_no_slot() {
    let phone = phone(mode(PhoneCleanup::ConfirmOnPhone));
    *phone.stub.already_open.lock().unwrap() = true;
    assert_eq!(phone.send(&phone.post(OPEN, "{}")).0, 200);
    *phone.stub.already_open.lock().unwrap() = false;
    assert_eq!(phone.send(&phone.post(OPEN, "{}")).0, 200);
    assert_eq!(
        code(&phone.send(&phone.post(OPEN, "{}"))),
        (429, Some("too_soon"))
    );
}

#[test]
fn ai_pick_requires_confirm_on_phone_and_returns_ids_and_summary() {
    let ask = phone(mode(PhoneCleanup::Ask));
    assert_eq!(
        code(&ask.send(&ask.post("/api/cleanup/ai-pick", "{}"))),
        (403, Some("cleanup_disabled"))
    );

    let p = phone(mode(PhoneCleanup::ConfirmOnPhone));
    let (status, body) = p.send(&p.post("/api/cleanup/ai-pick", "{}"));
    assert_eq!(status, 200);
    assert_eq!(body["ids"], json!([0, 2]));
    assert_eq!(body["source"], "rules");
    assert_eq!(p.calls(), ["cleanup_ai_pick"]);
}

#[test]
fn a_wrong_method_is_405_so_an_old_route_is_never_mistaken_for_an_old_computer() {
    let phone = phone(mode(PhoneCleanup::ConfirmOnPhone));
    let post = phone.post(VIEW, "{}");
    assert_eq!(phone.send(&post).0, 405);
    for path in [OPEN, REMOVE, CANCEL] {
        let get = request(Method::Get, path, HOST, Some(&phone.token), None);
        assert_eq!(phone.send(&get).0, 405, "{path}");
    }
    let unpaired = request(Method::Get, VIEW, HOST, Some("wrong"), None);
    assert_eq!(phone.send(&unpaired).0, 401);
    assert!(phone.calls().is_empty());
}

#[test]
fn the_overview_carries_the_setting_beside_the_old_flag() {
    for (setting, word, asks) in [
        (PhoneCleanup::Off, "off", false),
        (PhoneCleanup::Ask, "ask", true),
        (PhoneCleanup::ConfirmOnPhone, "confirm_on_phone", true),
    ] {
        let phone = phone(mode(setting));
        let overview = request(Method::Get, "/api/overview", HOST, Some(&phone.token), None);
        let (status, body) = phone.send(&overview);
        assert_eq!(status, 200);
        assert_eq!(
            (&body["phone_cleanup"], &body["cleanup_request"]),
            (&json!(word), &json!(asks))
        );
    }
}

#[gpui::test]
fn the_window_is_read_without_opening_its_drawer(cx: &mut gpui::TestAppContext) {
    let handle = cx.add_window(fixture_window);
    let view = cx.update(read_window).unwrap();
    assert_eq!(view["state"], json!({ "state": "closed" }));
    assert_eq!((&view["scan"], &view["lines"]), (&Value::Null, &json!([])));
    let state = handle
        .update(cx, |view, _, _| view.control_cleanup_state())
        .unwrap();
    assert_eq!(state, crate::cleanup::State::Closed);
}

#[gpui::test]
fn a_pick_without_a_drawer_is_refused_as_changed(cx: &mut gpui::TestAppContext) {
    cx.add_window(fixture_window);
    let request = PhoneRequest {
        device: "Phone".to_owned(),
        ids: vec![0],
        scan: ScanRef { id: 1, window: 1 },
    };
    let refused = cx.update(|cx| remove_in_window(cx, request)).unwrap();
    assert!(matches!(refused, Err(PhoneRefusal::Changed)), "{refused:?}");
}

#[gpui::test]
fn a_cancel_finds_its_window_by_id_whichever_is_active(cx: &mut gpui::TestAppContext) {
    let first = cx.add_window(fixture_window).window_id().as_u64();
    let second = cx.add_window(fixture_window).window_id().as_u64();
    for id in [first, second] {
        let found = cx.update(|cx| window_by_id(cx, id));
        assert_eq!(found.map(|found| found.window_id().as_u64()), Some(id));
    }
    let unknown = first.max(second) + 1;
    assert!(cx.update(|cx| window_by_id(cx, unknown)).is_none());
    let gone = ScanRef {
        id: 1,
        window: unknown,
    };
    let gone = cx.update(|cx| cancel_in_window(cx, gone)).unwrap();
    assert!(
        matches!(gone, Err(PhoneRefusal::NothingPending)),
        "{gone:?}"
    );
    // Both windows are reached whichever is active; with no drawer, nothing
    // waits. Clearing a waiting countdown is the window's own test.
    for window in [first, second] {
        let scan = ScanRef { id: 1, window };
        let idle = cx.update(|cx| cancel_in_window(cx, scan)).unwrap();
        assert!(
            matches!(idle, Err(PhoneRefusal::NothingPending)),
            "{idle:?}"
        );
    }
}
