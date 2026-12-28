//! `GET /api/cleanup`'s `auto` field and `POST /api/cleanup/auto`,
//! `/auto/run` and `/auto/cancel`: the setting and the secret that gate
//! them, the nonce confirm a phone's first turn-on needs, stamped with its
//! own device id, SSH devices left to the computer, the cooldowns, and the
//! codes a run now's refusal becomes.
use super::api::{HOST, Stub, request};
use super::terminal::{KEY, LAN, with_key};
use crate::config::{AutoChange, AutoScopes, Cleanup};
use crate::housekeeping::{
    JobKind, JobResult, Outcome, Record, Trigger,
    run::RunId,
    state::{Found, Read, SkipReason, State},
};
use crate::remote::{
    api::{Api, Failure},
    cleanup_auto::{self, NONCE_FOR, PHONE_RECORDS, VIEW_FOR},
    config::{PhoneCleanup, Settings},
    devices::Store,
    http::{Method, Request},
};
use serde_json::{Value, json};
use std::{
    net::IpAddr,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

const VIEW: &str = "/api/cleanup";
const AUTO: &str = "/api/cleanup/auto";
const RUN: &str = "/api/cleanup/auto/run";
const CANCEL: &str = "/api/cleanup/auto/cancel";
const NAME: &str = "Phone";

/// Automatic clean up's config and state file, kept in memory: what the
/// routes wrote, and the answers the window gives.
#[derive(Default)]
pub(in crate::remote::tests) struct Fake {
    cancel: Mutex<Option<bool>>,
    cancels: Mutex<Vec<RunId>>,
    /// None reads as a config that cannot be read.
    config: Mutex<Option<Cleanup>>,
    /// How often the config and the state file were read.
    disk_reads: Mutex<usize>,
    /// None reads as `ok`.
    found: Mutex<Option<Found>>,
    /// What a junk run now answers; None is a failure.
    pub(super) junk_run: Mutex<Option<Result<(), SkipReason>>>,
    pub(super) junk_runs: Mutex<Vec<String>>,
    pub(super) junk_writes: Mutex<Vec<crate::config::JunkChange>>,
    run: Mutex<Option<Result<RunId, SkipReason>>>,
    runs: Mutex<Vec<String>>,
    state: Mutex<State>,
    writes: Mutex<Vec<AutoChange>>,
}

impl Fake {
    pub(super) fn config(&self) -> Result<Cleanup, Failure> {
        *self.disk_reads.lock().unwrap() += 1;
        self.config
            .lock()
            .unwrap()
            .clone()
            .ok_or(Failure::Unavailable)
    }

    pub(super) fn read(&self) -> Result<Read, Failure> {
        *self.disk_reads.lock().unwrap() += 1;
        let found = self.found.lock().unwrap().unwrap_or(Found::Ok);
        let state = match found {
            Found::Ok => self.state.lock().unwrap().clone(),
            _ => State::default(),
        };
        Ok(Read { found, state })
    }

    pub(super) fn update(&self, change: &mut dyn FnMut(&mut State)) -> cleanup_auto::Saved {
        if *self.found.lock().unwrap() == Some(Found::OtherVersion) {
            return Err(cleanup_auto::Error::Save(Box::new(
                crate::Error::Housekeeping(crate::housekeeping::Error::OtherVersion),
            )));
        }
        change(&mut self.state.lock().unwrap());
        Ok(())
    }

    pub(super) fn write(&self, change: AutoChange) -> cleanup_auto::Saved {
        let mut config = self.config.lock().unwrap();
        let config = config
            .as_mut()
            .ok_or(cleanup_auto::Error::App(Failure::Unavailable))?;
        change.apply(config);
        self.writes.lock().unwrap().push(change);
        Ok(())
    }

    pub(super) fn junk_write(&self, change: crate::config::JunkChange) -> cleanup_auto::Saved {
        let mut config = self.config.lock().unwrap();
        let config = config
            .as_mut()
            .ok_or(cleanup_auto::Error::App(Failure::Unavailable))?;
        change.apply(config);
        self.junk_writes.lock().unwrap().push(change);
        Ok(())
    }

    pub(super) fn junk_run(&self, device: &str) -> Result<Result<(), SkipReason>, Failure> {
        self.junk_runs.lock().unwrap().push(device.to_owned());
        self.junk_run
            .lock()
            .unwrap()
            .take()
            .ok_or(Failure::Unavailable)
    }

    pub(super) fn run(&self, device: &str) -> Result<Result<RunId, SkipReason>, Failure> {
        self.runs.lock().unwrap().push(device.to_owned());
        self.run.lock().unwrap().take().ok_or(Failure::Unavailable)
    }

    pub(super) fn cancel(&self, run: RunId) -> Result<bool, Failure> {
        self.cancels.lock().unwrap().push(run);
        self.cancel
            .lock()
            .unwrap()
            .take()
            .ok_or(Failure::Unavailable)
    }
}

fn run_id(id: u64) -> RunId {
    serde_json::from_value(json!(id)).unwrap()
}

pub(super) struct Paired {
    pub(super) id: String,
    pub(super) token: String,
}

pub(super) struct Phones {
    api: Api,
    pub(super) now: Instant,
    store: Arc<Store>,
    pub(super) stub: Arc<Stub>,
    _dir: tempfile::TempDir,
}

/// `confirm_on_phone` on the LAN with a secret key, the terminal off.
pub(super) fn keyed() -> Settings {
    keyed_as(PhoneCleanup::ConfirmOnPhone)
}

pub(super) fn keyed_as(setting: PhoneCleanup) -> Settings {
    let bind: IpAddr = LAN;
    let setting = match setting {
        PhoneCleanup::Off => "off",
        PhoneCleanup::Ask => "ask",
        PhoneCleanup::ConfirmOnPhone => "confirm_on_phone",
    };
    Settings::parse(&format!(
        "enabled = true\nbind = \"{bind}\"\nterminal_secret = \"{KEY}\"\nphone_cleanup = \"{setting}\""
    ))
    .unwrap()
}

pub(super) fn phones(settings: Settings) -> Phones {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let stub = Arc::new(Stub::default());
    *stub.auto.config.lock().unwrap() = Some(Cleanup::default());
    let api = Api::new(settings, store.clone(), stub.clone());
    Phones {
        api,
        now: Instant::now(),
        store,
        stub,
        _dir: dir,
    }
}

impl Phones {
    pub(super) fn pair(&self) -> Paired {
        let code = self.store.begin_pairing(self.now).unwrap();
        let body = json!({ "code": code.digits, "name": NAME }).to_string();
        let paired = self.api.handle(
            &request(Method::Post, "/api/pair", HOST, None, Some(&body)),
            self.now,
            1_700_000_000,
        );
        let paired: Value = serde_json::from_slice(&paired.body).unwrap();
        Paired {
            id: paired["device"]["id"].as_str().unwrap().to_owned(),
            token: paired["token"].as_str().unwrap().to_owned(),
        }
    }

    pub(super) fn send_at(&self, request: &Request, now: Instant) -> (u16, Value) {
        let response = self.api.handle(request, now, 1_700_000_000);
        let body = serde_json::from_slice(&response.body).unwrap_or(Value::Null);
        (response.status, body)
    }

    pub(super) fn post_at(
        &self,
        phone: &Paired,
        path: &str,
        body: &Value,
        now: Instant,
    ) -> (u16, Value) {
        let body = body.to_string();
        let posted = request(Method::Post, path, HOST, Some(&phone.token), Some(&body));
        self.send_at(&with_key(posted, KEY), now)
    }

    pub(super) fn post(&self, phone: &Paired, path: &str, body: &Value) -> (u16, Value) {
        self.post_at(phone, path, body, self.now)
    }

    pub(super) fn get(&self, phone: &Paired, key: bool) -> (u16, Value) {
        let got = request(Method::Get, VIEW, HOST, Some(&phone.token), None);
        let got = if key { with_key(got, KEY) } else { got };
        self.send_at(&got, self.now)
    }

    pub(super) fn config(&self) -> Cleanup {
        self.stub.auto.config.lock().unwrap().clone().unwrap()
    }

    pub(super) fn set_config(&self, change: impl FnOnce(&mut Cleanup)) {
        change(self.stub.auto.config.lock().unwrap().as_mut().unwrap());
    }

    pub(super) fn state(&self) -> State {
        self.stub.auto.state.lock().unwrap().clone()
    }

    pub(super) fn set_state(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.stub.auto.state.lock().unwrap());
    }

    fn writes(&self) -> Vec<AutoChange> {
        self.stub.auto.writes.lock().unwrap().clone()
    }
}

pub(super) fn code(answer: &(u16, Value)) -> (u16, Option<&str>) {
    (answer.0, answer.1["error"].as_str())
}

fn after_scan() -> Value {
    json!({ "after_scan": true })
}

/// The confirm a first turn-on asks for, repeated with its nonce.
pub(super) fn confirmed(first: &(u16, Value), body: &Value) -> Value {
    assert_eq!(code(first), (409, Some("confirm_needed")), "{first:?}");
    let mut body = body.clone();
    body["confirm"] = first.1["nonce"].clone();
    body
}

#[test]
fn off_and_ask_refuse_every_change_without_reaching_the_app() {
    for setting in [PhoneCleanup::Off, PhoneCleanup::Ask] {
        let phones = phones(keyed_as(setting));
        let phone = phones.pair();
        for (path, body) in [
            (AUTO, after_scan()),
            (AUTO, json!({ "after_scan": false })),
            (RUN, json!({})),
            (CANCEL, json!({ "run": 1 })),
        ] {
            let answer = phones.post(&phone, path, &body);
            assert_eq!(code(&answer), (403, Some("cleanup_disabled")), "{path}");
        }
        assert!(phones.writes().is_empty());
        assert!(phones.stub.auto.runs.lock().unwrap().is_empty());
        assert!(phones.stub.auto.cancels.lock().unwrap().is_empty());
    }
}

#[test]
fn every_change_needs_the_secret() {
    let phones = phones(keyed());
    let phone = phones.pair();
    for (path, body) in [
        (AUTO, after_scan()),
        (RUN, json!({})),
        (CANCEL, json!({ "run": 1 })),
    ] {
        let body = body.to_string();
        let posted = request(Method::Post, path, HOST, Some(&phone.token), Some(&body));
        let (status, _) = phones.send_at(&posted, phones.now);
        assert!(matches!(status, 401 | 403), "{path}: {status}");
        let posted = request(Method::Post, path, HOST, Some(&phone.token), Some(&body));
        let (status, _) = phones.send_at(&with_key(posted, "wrong-horse-battery"), phones.now);
        assert!(matches!(status, 401 | 403), "{path}: {status}");
    }
    assert!(phones.writes().is_empty());
    assert!(phones.stub.auto.runs.lock().unwrap().is_empty());
}

#[test]
fn the_routes_take_only_post() {
    let phones = phones(keyed());
    let phone = phones.pair();
    for path in [AUTO, RUN, CANCEL] {
        let got = request(Method::Get, path, HOST, Some(&phone.token), None);
        let answer = phones.send_at(&with_key(got, KEY), phones.now);
        assert_eq!(code(&answer), (405, Some("method")), "{path}");
    }
}

#[test]
fn a_first_turn_on_asks_to_confirm_then_stamps_this_device_s_id_and_arms() {
    let phones = phones(keyed());
    let phone = phones.pair();
    let first = phones.post(&phone, AUTO, &after_scan());
    assert_eq!(first.1["confirm_needed"], json!(true));
    assert_eq!(first.1["scopes"], json!(["after_scan"]));
    assert_eq!(first.1["expires_in"], json!(NONCE_FOR.as_secs()));
    assert!(!first.1["text"]["deletes"].as_array().unwrap().is_empty());
    assert!(!first.1["text"]["never"].as_array().unwrap().is_empty());
    // Asking writes nothing.
    assert!(phones.writes().is_empty());
    assert!(!phones.state().consent.files.after_scan.armed);
    let answer = phones.post(&phone, AUTO, &confirmed(&first, &after_scan()));
    assert_eq!(answer.0, 200, "{answer:?}");
    assert_eq!(phones.writes(), [AutoChange::AfterScan(true)]);
    let consent = phones.state().consent.files.after_scan;
    assert!(consent.armed);
    assert!(consent.phones.contains_key(&phone.id), "{consent:?}");
    // The name the phone gave proves nothing and is never the key.
    assert!(!consent.phones.contains_key(NAME));
    assert_eq!(answer.1["auto"]["after_scan"], json!(true));
    assert_eq!(answer.1["auto"]["consent"]["after_scan"], json!("on"));
}

#[test]
fn a_settings_stamp_alone_still_asks_the_phone_to_confirm() {
    let phones = phones(keyed());
    let phone = phones.pair();
    phones.set_state(|state| {
        state.grant_settings(
            AutoScopes {
                after_scan: true,
                ..AutoScopes::default()
            },
            chrono::Utc::now(),
        );
        state.follow_config(AutoScopes::default());
    });
    let answer = phones.post(&phone, AUTO, &after_scan());
    assert_eq!(code(&answer), (409, Some("confirm_needed")));
    assert!(phones.writes().is_empty());
}

#[test]
fn the_same_device_turns_on_again_at_once_and_another_device_confirms() {
    let phones = phones(keyed());
    let (phone, other) = (phones.pair(), phones.pair());
    assert_ne!(phone.id, other.id);
    let first = phones.post(&phone, AUTO, &after_scan());
    assert_eq!(
        phones
            .post(&phone, AUTO, &confirmed(&first, &after_scan()))
            .0,
        200
    );
    let later = phones.now + Duration::from_secs(31);
    let off = phones.post_at(&phone, AUTO, &json!({ "after_scan": false }), later);
    assert_eq!(off.0, 200, "{off:?}");
    assert!(
        !phones.state().consent.files.after_scan.armed,
        "turning off disarms"
    );
    let later = later + Duration::from_secs(31);
    // Another phone's stamp does not count for it.
    let answer = phones.post_at(&other, AUTO, &after_scan(), later);
    assert_eq!(code(&answer), (409, Some("confirm_needed")));
    let again = phones.post_at(&phone, AUTO, &after_scan(), later);
    assert_eq!(again.0, 200, "{again:?}");
    assert!(phones.state().consent.files.after_scan.armed);
}

#[test]
fn a_wrong_reused_expired_other_device_or_other_scope_nonce_is_refused() {
    let phones = phones(keyed());
    let (phone, other) = (phones.pair(), phones.pair());
    let schedule = json!({ "every_hours": 24 });
    let check = |answer: (u16, Value)| {
        assert_eq!(code(&answer), (409, Some("confirm_needed")), "{answer:?}");
        answer
    };
    // Wrong: a fresh confirm comes back.
    let first = check(phones.post(&phone, AUTO, &after_scan()));
    let mut wrong = after_scan();
    wrong["confirm"] = json!("0123456789abcdef0123456789abcdef");
    let fresh = check(phones.post(&phone, AUTO, &wrong));
    assert_ne!(fresh.1["nonce"], first.1["nonce"]);
    // The old one was spent by the wrong try.
    check(phones.post(&phone, AUTO, &confirmed(&first, &after_scan())));
    // Another device's nonce.
    let mine = check(phones.post(&phone, AUTO, &after_scan()));
    check(phones.post(&other, AUTO, &confirmed(&mine, &after_scan())));
    // Another scope's nonce.
    let mine = check(phones.post(&phone, AUTO, &after_scan()));
    check(phones.post(&phone, AUTO, &confirmed(&mine, &schedule)));
    // Expired.
    let mine = check(phones.post(&phone, AUTO, &after_scan()));
    let late = phones.now + NONCE_FOR + Duration::from_secs(1);
    check(phones.post_at(&phone, AUTO, &confirmed(&mine, &after_scan()), late));
    assert!(phones.writes().is_empty());
    // Reused after it worked, for a scope this device has no stamp for.
    let mine = check(phones.post(&phone, AUTO, &after_scan()));
    assert_eq!(
        phones
            .post(&phone, AUTO, &confirmed(&mine, &after_scan()))
            .0,
        200
    );
    let later = phones.now + Duration::from_secs(31);
    let reused = phones.post_at(&phone, AUTO, &confirmed(&mine, &schedule), later);
    assert_eq!(code(&reused), (409, Some("confirm_needed")));
    assert_eq!(phones.writes(), [AutoChange::AfterScan(true)]);
}

#[test]
fn a_phone_never_turns_ssh_devices_on_but_turns_them_off() {
    let phones = phones(keyed());
    let phone = phones.pair();
    let answer = phones.post(&phone, AUTO, &json!({ "ssh": true }));
    assert_eq!(code(&answer), (403, Some("ssh_at_computer")));
    assert!(phones.writes().is_empty());
    phones.set_config(|config| {
        config.auto_after_scan = true;
        config.auto_ssh = true;
    });
    let both = AutoScopes {
        after_scan: true,
        ssh: true,
        ..AutoScopes::default()
    };
    phones.set_state(|state| state.grant_settings(both, chrono::Utc::now()));
    let answer = phones.post(&phone, AUTO, &json!({ "ssh": false }));
    assert_eq!(answer.0, 200, "{answer:?}");
    assert_eq!(phones.writes(), [AutoChange::Ssh(false)]);
    let consent = phones.state().consent.files;
    assert!(!consent.ssh.armed);
    assert!(
        consent.ssh.settings.is_some(),
        "turning off keeps the stamp"
    );
    assert!(consent.after_scan.armed, "other scopes stay");
}

#[test]
fn the_interval_changes_at_once_within_its_bounds() {
    let phones = phones(keyed());
    let phone = phones.pair();
    phones.set_config(|config| config.auto_every_hours = 24);
    let schedule = AutoScopes {
        schedule: true,
        ..AutoScopes::default()
    };
    phones.set_state(|state| state.grant_settings(schedule, chrono::Utc::now()));
    for hours in [1, 5, 2161] {
        let answer = phones.post(&phone, AUTO, &json!({ "every_hours": hours }));
        assert_eq!(code(&answer), (400, Some("bad_request")), "{hours}");
    }
    let answer = phones.post(&phone, AUTO, &json!({ "every_hours": 48 }));
    assert_eq!(answer.0, 200, "{answer:?}");
    assert_eq!(phones.config().auto_every_hours, 48);
    assert!(phones.state().consent.files.schedule.armed);
    let later = phones.now + Duration::from_secs(31);
    let off = phones.post_at(&phone, AUTO, &json!({ "every_hours": 0 }), later);
    assert_eq!(off.0, 200, "{off:?}");
    assert_eq!(
        phones.writes(),
        [AutoChange::EveryHours(48), AutoChange::EveryHours(0)]
    );
    assert!(!phones.state().consent.files.schedule.armed);
}

#[test]
fn a_body_that_is_not_a_change_is_refused() {
    let phones = phones(keyed());
    let phone = phones.pair();
    for body in [
        json!({}),
        json!({ "confirm": "abc" }),
        json!({ "after_scan": "yes" }),
        json!({ "every_hours": -1 }),
        json!({ "after_scan": true, "device": "someone else" }),
        json!({ "after_scan": true, "confirm": "x".repeat(65) }),
    ] {
        let answer = phones.post(&phone, AUTO, &body);
        assert_eq!(code(&answer), (400, Some("bad_request")), "{body}");
    }
}

#[test]
fn a_change_keeps_its_slot_and_a_refused_one_gives_it_back() {
    let phones = phones(keyed());
    let phone = phones.pair();
    // Two confirms asked in a row: neither changed anything.
    let first = phones.post(&phone, AUTO, &after_scan());
    let second = phones.post(&phone, AUTO, &after_scan());
    assert_eq!(code(&second), (409, Some("confirm_needed")));
    assert_eq!(
        phones
            .post(&phone, AUTO, &confirmed(&second, &after_scan()))
            .0,
        200
    );
    let _ = first;
    let soon = phones.post(&phone, AUTO, &json!({ "after_scan": false }));
    assert_eq!(code(&soon), (429, Some("too_soon")));
    let later = phones.now + Duration::from_secs(31);
    assert_eq!(
        phones
            .post_at(&phone, AUTO, &json!({ "after_scan": false }), later)
            .0,
        200
    );
}

#[test]
fn another_version_s_state_refuses_a_turn_on_but_not_a_turn_off() {
    let phones = phones(keyed());
    let phone = phones.pair();
    *phones.stub.auto.found.lock().unwrap() = Some(Found::OtherVersion);
    let answer = phones.post(&phone, AUTO, &after_scan());
    assert_eq!(code(&answer), (409, Some("other_version")));
    assert!(phones.writes().is_empty());
    phones.set_config(|config| config.auto_after_scan = true);
    let off = phones.post(&phone, AUTO, &json!({ "after_scan": false }));
    assert_eq!(off.0, 200, "{off:?}");
    assert_eq!(phones.writes(), [AutoChange::AfterScan(false)]);
}

#[test]
fn run_now_needs_the_schedule_on_and_confirmed() {
    let phones = phones(keyed());
    let phone = phones.pair();
    let answer = phones.post(&phone, RUN, &json!({}));
    assert_eq!(
        (answer.0, answer.1["reason"].as_str()),
        (409, Some("schedule_off"))
    );
    phones.set_config(|config| config.auto_every_hours = 24);
    let answer = phones.post(&phone, RUN, &json!({}));
    assert_eq!(
        (answer.0, answer.1["reason"].as_str()),
        (409, Some("not_confirmed"))
    );
    // The after-scan consent does not stand in for the schedule's.
    phones.set_state(|state| {
        state.grant_settings(
            AutoScopes {
                after_scan: true,
                ..AutoScopes::default()
            },
            chrono::Utc::now(),
        )
    });
    let answer = phones.post(&phone, RUN, &json!({}));
    assert_eq!(answer.1["reason"], json!("not_confirmed"));
    assert!(phones.stub.auto.runs.lock().unwrap().is_empty());
}

fn scheduled(phones: &Phones) {
    phones.set_config(|config| config.auto_every_hours = 24);
    let schedule = AutoScopes {
        schedule: true,
        ..AutoScopes::default()
    };
    phones.set_state(|state| state.grant_settings(schedule, chrono::Utc::now()));
}

#[test]
fn run_now_starts_for_this_device_s_id_and_keeps_its_slot() {
    let phones = phones(keyed());
    let phone = phones.pair();
    scheduled(&phones);
    phones.set_config(|config| config.auto_delay_secs = 77);
    *phones.stub.auto.run.lock().unwrap() = Some(Ok(run_id(7)));
    let answer = phones.post(&phone, RUN, &json!({}));
    assert_eq!(answer.0, 202, "{answer:?}");
    assert_eq!(answer.1["run"], json!(7));
    // The countdown the window really runs, which waits for the scan and
    // the pick first.
    let trigger = Trigger::PhoneRunNow {
        device_id: phone.id.clone(),
    };
    let countdown = crate::window::automatic_countdown_secs(&trigger, 77);
    assert_eq!(answer.1["starts_in"], json!(countdown));
    assert_eq!(answer.1["after_scan_and_pick"], json!(true));
    assert_eq!(
        *phones.stub.auto.runs.lock().unwrap(),
        std::slice::from_ref(&phone.id)
    );
    let soon = phones.post(&phone, RUN, &json!({}));
    assert_eq!(code(&soon), (429, Some("too_soon")));
    // A body is `{}` or nothing.
    let later = phones.now + Duration::from_secs(31);
    let answer = phones.post_at(&phone, RUN, &json!({ "host": "server" }), later);
    assert_eq!(code(&answer), (400, Some("bad_request")));
}

#[test]
fn a_run_now_the_computer_refuses_says_why_and_gives_its_slot_back() {
    let phones = phones(keyed());
    let phone = phones.pair();
    scheduled(&phones);
    for (skip, reason) in [
        (SkipReason::Busy, "busy"),
        (SkipReason::Countdown, "countdown"),
        (SkipReason::DrawerOpen, "drawer_open"),
        (SkipReason::NoLocalPeer, "not_local"),
        (SkipReason::NotConfirmed, "not_confirmed"),
        (SkipReason::OtherProcess, "other_process"),
    ] {
        *phones.stub.auto.run.lock().unwrap() = Some(Err(skip));
        let answer = phones.post(&phone, RUN, &json!({}));
        assert_eq!((answer.0, answer.1["reason"].as_str()), (409, Some(reason)));
    }
    // The app not answering gives the slot back too.
    let answer = phones.post(&phone, RUN, &json!({}));
    assert_eq!(code(&answer), (504, Some("unavailable")));
    *phones.stub.auto.run.lock().unwrap() = Some(Ok(run_id(3)));
    assert_eq!(phones.post(&phone, RUN, &json!({})).0, 202);
}

#[test]
fn cancel_names_its_run_and_has_no_cooldown() {
    let phones = phones(keyed());
    let phone = phones.pair();
    for body in [
        json!({}),
        json!({ "run": "7" }),
        json!({ "run": 7, "scan": 1 }),
    ] {
        let answer = phones.post(&phone, CANCEL, &body);
        assert_eq!(code(&answer), (400, Some("bad_request")), "{body}");
    }
    *phones.stub.auto.cancel.lock().unwrap() = Some(true);
    let answer = phones.post(&phone, CANCEL, &json!({ "run": 7 }));
    assert_eq!((answer.0, &answer.1["cancelled"]), (200, &json!(true)));
    *phones.stub.auto.cancel.lock().unwrap() = Some(false);
    let answer = phones.post(&phone, CANCEL, &json!({ "run": 8 }));
    assert_eq!(
        (answer.0, answer.1["reason"].as_str()),
        (409, Some("nothing_running"))
    );
    assert_eq!(
        *phones.stub.auto.cancels.lock().unwrap(),
        [run_id(7), run_id(8)]
    );
}

fn record(id: u64) -> Record {
    Record {
        at: chrono::Utc::now(),
        host: None,
        id: run_id(id),
        items: vec!["/w/lib/target".to_owned()],
        kind: JobKind::Files,
        more: 0,
        outcome: Outcome::Done,
        result: JobResult::nothing(JobKind::Files),
        skipped: None,
        trigger: Trigger::PhoneRunNow {
            device_id: "a1".to_owned(),
        },
    }
}

#[test]
fn any_phone_reads_the_flags_and_only_past_the_gate_the_rest() {
    let phones = phones(keyed_as(PhoneCleanup::Ask));
    let phone = phones.pair();
    phones.set_config(|config| config.auto_every_hours = 24);
    let (status, body) = phones.get(&phone, false);
    assert_eq!(status, 200);
    assert_eq!(
        body["auto"],
        json!({ "after_scan": false, "every_hours": 24, "ssh": false })
    );
    // No config to read, once what was read is old: no field.
    *phones.stub.auto.config.lock().unwrap() = None;
    let got = request(Method::Get, VIEW, HOST, Some(&phone.token), None);
    let (_, body) = phones.send_at(&got, phones.now + VIEW_FOR);
    assert!(body.get("auto").is_none(), "{body}");
}

#[test]
fn past_the_gate_the_view_carries_consent_the_next_run_and_the_last_records() {
    let phones = phones(keyed());
    let phone = phones.pair();
    scheduled(&phones);
    phones.set_state(|state| {
        for id in 0..(PHONE_RECORDS as u64 + 3) {
            state.push_record(record(id));
        }
    });
    let (status, body) = phones.get(&phone, true);
    assert_eq!(status, 200, "{body}");
    let auto = &body["auto"];
    assert_eq!(auto["every_hours"], json!(24));
    assert_eq!(auto["consent"]["schedule"], json!("on"));
    assert_eq!(auto["consent"]["after_scan"], json!("off"));
    assert!(auto["next_due"].is_object(), "{auto}");
    assert_eq!(auto["running"], Value::Null);
    let history = auto["history"].as_array().unwrap();
    assert_eq!(history.len(), PHONE_RECORDS);
    assert_eq!(
        history[0]["trigger"],
        json!({ "by": "phone_run_now", "device_id": "a1" })
    );
    // Without the key, nothing at all.
    let (status, body) = phones.get(&phone, false);
    assert!(matches!(status, 401 | 403), "{status} {body}");
}

#[test]
fn a_change_that_changes_nothing_gives_its_slot_back() {
    let phones = phones(keyed());
    let phone = phones.pair();
    let answer = phones.post(&phone, AUTO, &json!({ "after_scan": false }));
    assert_eq!(answer.0, 200, "{answer:?}");
    assert!(phones.writes().is_empty());
    // The slot is free: a real change goes through at once.
    let first = phones.post(&phone, AUTO, &after_scan());
    assert_eq!(
        phones
            .post(&phone, AUTO, &confirmed(&first, &after_scan()))
            .0,
        200
    );
    let soon = phones.post(&phone, AUTO, &json!({ "after_scan": false }));
    assert_eq!(code(&soon), (429, Some("too_soon")));
}

#[test]
fn turning_off_the_last_scope_also_disarms_ssh_devices() {
    let phones = phones(keyed());
    let phone = phones.pair();
    phones.set_config(|config| {
        config.auto_after_scan = true;
        config.auto_ssh = true;
    });
    let both = AutoScopes {
        after_scan: true,
        ssh: true,
        ..AutoScopes::default()
    };
    phones.set_state(|state| state.grant_settings(both, chrono::Utc::now()));
    let answer = phones.post(&phone, AUTO, &json!({ "after_scan": false }));
    assert_eq!(answer.0, 200, "{answer:?}");
    // `auto_ssh` stays in the file, but with no run on SSH devices act on
    // nothing, so its consent is disarmed too, its stamp kept.
    assert_eq!(phones.writes(), [AutoChange::AfterScan(false)]);
    let consent = phones.state().consent.files;
    assert!(!consent.after_scan.armed);
    assert!(!consent.ssh.armed);
    assert!(consent.ssh.settings.is_some());
}

#[test]
fn polling_the_view_reads_the_disk_once_per_few_seconds_and_again_after_a_change() {
    let phones = phones(keyed());
    let phone = phones.pair();
    let reads = || *phones.stub.auto.disk_reads.lock().unwrap();
    assert_eq!(phones.get(&phone, true).0, 200);
    let once = reads();
    assert!(once > 0);
    for _ in 0..5 {
        assert_eq!(phones.get(&phone, true).0, 200);
    }
    assert_eq!(reads(), once, "polls within the window reuse what was read");
    let later = phones.now + VIEW_FOR;
    let got = request(Method::Get, VIEW, HOST, Some(&phone.token), None);
    assert_eq!(phones.send_at(&with_key(got, KEY), later).0, 200);
    assert!(reads() > once, "read again once it is old");
    // A change is seen at once.
    let first = phones.post_at(&phone, AUTO, &after_scan(), later);
    let changed = phones.post_at(&phone, AUTO, &confirmed(&first, &after_scan()), later);
    assert_eq!(changed.0, 200);
    let got = request(Method::Get, VIEW, HOST, Some(&phone.token), None);
    let (_, body) = phones.send_at(&with_key(got, KEY), later);
    assert_eq!(body["auto"]["after_scan"], json!(true));
    assert_eq!(body["auto"]["consent"]["after_scan"], json!("on"));
}
