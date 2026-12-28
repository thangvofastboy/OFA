//! `GET /api/cleanup`'s `junk` field and `POST /api/cleanup/junk` and
//! `/junk/run`: the setting and the secret that gate them, the nonce a
//! phone's first turn-on needs, Docker stopping left to the computer, the
//! cooldowns, and a run now that needs the schedule armed.
use super::api::{HOST, request};
use super::cleanup_auto::{Phones, code, confirmed, keyed, keyed_as, phones};
use super::terminal::{KEY, with_key};
use crate::config::{Cleanup, JunkChange};
use crate::housekeeping::state::{Granter, SkipReason, junk::JunkScope};
use crate::remote::{config::PhoneCleanup, http::Method};
use serde_json::json;
use std::time::Duration;

const JUNK: &str = "/api/cleanup/junk";
const RUN: &str = "/api/cleanup/junk/run";

fn junk_writes(phones: &Phones) -> Vec<JunkChange> {
    phones.stub.auto.junk_writes.lock().unwrap().clone()
}

fn junk_runs(phones: &Phones) -> Vec<String> {
    phones.stub.auto.junk_runs.lock().unwrap().clone()
}

/// The junk schedule on at 15 minutes and armed by Settings.
fn scheduled(phones: &Phones) {
    phones.set_config(|cleanup| cleanup.junk_every_minutes = 15);
    phones.set_state(|state| {
        state
            .grant_junk(JunkScope::Schedule, &Granter::Settings, chrono::Utc::now())
            .unwrap();
    });
}

#[test]
fn off_and_ask_refuse_every_change_without_reaching_the_app() {
    for setting in [PhoneCleanup::Off, PhoneCleanup::Ask] {
        let phones = phones(keyed_as(setting));
        let phone = phones.pair();
        for (path, body) in [
            (JUNK, json!({ "every_minutes": 15 })),
            (JUNK, json!({ "every_minutes": 0 })),
            (RUN, json!({})),
        ] {
            let answer = phones.post(&phone, path, &body);
            assert_eq!(code(&answer), (403, Some("cleanup_disabled")), "{path}");
        }
        assert!(junk_writes(&phones).is_empty() && junk_runs(&phones).is_empty());
    }
}

#[test]
fn every_change_needs_the_secret_and_post() {
    let phones = phones(keyed());
    let phone = phones.pair();
    for path in [JUNK, RUN] {
        let body = json!({ "every_minutes": 15 }).to_string();
        let posted = request(Method::Post, path, HOST, Some(&phone.token), Some(&body));
        let (status, _) = phones.send_at(&posted, phones.now);
        assert!(matches!(status, 401 | 403), "{path}: {status}");
        let got = request(Method::Get, path, HOST, Some(&phone.token), None);
        let answer = phones.send_at(&with_key(got, KEY), phones.now);
        assert_eq!(code(&answer), (405, Some("method")), "{path}");
    }
    assert!(junk_writes(&phones).is_empty() && junk_runs(&phones).is_empty());
}

#[test]
fn a_first_turn_on_asks_to_confirm_then_stamps_this_device_and_arms() {
    let phones = phones(keyed());
    let phone = phones.pair();
    let on = json!({ "every_minutes": 15 });
    let first = phones.post(&phone, JUNK, &on);
    assert_eq!(first.1["scopes"], json!(["schedule"]));
    assert!(!first.1["text"]["stops"].as_array().unwrap().is_empty());
    assert!(!first.1["text"]["never"].as_array().unwrap().is_empty());
    assert!(junk_writes(&phones).is_empty(), "asking writes nothing");
    assert!(!phones.state().consent.processes.schedule.armed);
    let answer = phones.post(&phone, JUNK, &confirmed(&first, &on));
    assert_eq!(answer.0, 200, "{answer:?}");
    assert_eq!(junk_writes(&phones), [JunkChange::EveryMinutes(15)]);
    let consent = phones.state().consent.processes;
    assert!(consent.schedule.armed);
    assert!(consent.schedule.phones.contains_key(&phone.id));
    assert!(!consent.docker.armed, "a phone never arms Docker stopping");
    assert_eq!(answer.1["junk"]["every_minutes"], json!(15));
    assert_eq!(answer.1["junk"]["consent"]["schedule"], json!("on"));
}

#[test]
fn the_same_device_turns_on_again_at_once_and_a_wrong_nonce_is_refused() {
    let phones = phones(keyed());
    let phone = phones.pair();
    let on = json!({ "every_minutes": 15 });
    let first = phones.post(&phone, JUNK, &on);
    let mut wrong = on.clone();
    wrong["confirm"] = json!("0".repeat(32));
    assert_eq!(
        code(&phones.post(&phone, JUNK, &wrong)),
        (409, Some("confirm_needed"))
    );
    // The wrong try spent the first nonce too.
    let later = phones.now + Duration::from_secs(31);
    let spent = phones.post_at(&phone, JUNK, &confirmed(&first, &on), later);
    assert_eq!(code(&spent), (409, Some("confirm_needed")));
    let again = phones.post_at(&phone, JUNK, &confirmed(&spent, &on), later);
    assert_eq!(again.0, 200, "{again:?}");
    // Off, then on again from the same phone: armed without a confirm.
    let off = phones.post_at(
        &phone,
        JUNK,
        &json!({ "every_minutes": 0 }),
        later + Duration::from_secs(31),
    );
    assert_eq!(off.0, 200, "{off:?}");
    assert!(!phones.state().consent.processes.schedule.armed);
    let back = phones.post_at(&phone, JUNK, &on, later + Duration::from_secs(62));
    assert_eq!(back.0, 200, "{back:?}");
    assert!(phones.state().consent.processes.schedule.armed);
}

#[test]
fn a_phone_never_turns_docker_on_but_turns_it_off() {
    let phones = phones(keyed());
    let phone = phones.pair();
    let answer = phones.post(&phone, JUNK, &json!({ "docker": true }));
    assert_eq!(code(&answer), (403, Some("docker_at_computer")));
    assert!(junk_writes(&phones).is_empty());
    phones.set_config(|cleanup| cleanup.junk_docker = true);
    let answer = phones.post(&phone, JUNK, &json!({ "docker": false }));
    assert_eq!(answer.0, 200, "{answer:?}");
    assert_eq!(junk_writes(&phones), [JunkChange::Docker(false)]);
}

#[test]
fn the_interval_is_bounded_and_a_body_that_is_not_a_change_is_refused() {
    let phones = phones(keyed());
    let phone = phones.pair();
    for body in [
        json!({ "every_minutes": 5 }),
        json!({ "every_minutes": 20_000 }),
        json!({ "every_minutes": "15" }),
        json!({ "schedule": true }),
        json!({}),
    ] {
        let answer = phones.post(&phone, JUNK, &body);
        assert_eq!(code(&answer), (400, Some("bad_request")), "{body}");
    }
    assert!(junk_writes(&phones).is_empty());
}

#[test]
fn an_interval_change_while_armed_applies_at_once_and_keeps_its_slot() {
    let phones = phones(keyed());
    let phone = phones.pair();
    scheduled(&phones);
    let answer = phones.post(&phone, JUNK, &json!({ "every_minutes": 60 }));
    assert_eq!(answer.0, 200, "{answer:?}");
    assert_eq!(phones.config().junk_every_minutes, 60);
    let soon = phones.post(&phone, JUNK, &json!({ "every_minutes": 360 }));
    assert_eq!(code(&soon), (429, Some("too_soon")));
}

#[test]
fn run_now_needs_the_schedule_on_and_confirmed() {
    let phones = phones(keyed());
    let phone = phones.pair();
    let off = phones.post(&phone, RUN, &json!({}));
    assert_eq!(code(&off), (409, Some("schedule_off")));
    phones.set_config(|cleanup| cleanup.junk_every_minutes = 15);
    let unarmed = phones.post(&phone, RUN, &json!({}));
    assert_eq!(code(&unarmed), (409, Some("not_confirmed")));
    assert!(junk_runs(&phones).is_empty(), "refused before the app");
    scheduled(&phones);
    *phones.stub.auto.junk_run.lock().unwrap() = Some(Ok(()));
    let started = phones.post(&phone, RUN, &json!({}));
    assert_eq!(started.0, 202, "{started:?}");
    assert_eq!(started.1["started"], json!(true));
    assert_eq!(started.1["second_look_secs"], json!(60));
    assert_eq!(junk_runs(&phones), std::slice::from_ref(&phone.id));
    let soon = phones.post(&phone, RUN, &json!({}));
    assert_eq!(code(&soon), (429, Some("too_soon")));
}

#[test]
fn a_refused_run_now_says_why_and_gives_its_slot_back() {
    let phones = phones(keyed());
    let phone = phones.pair();
    scheduled(&phones);
    *phones.stub.auto.junk_run.lock().unwrap() = Some(Err(SkipReason::RunsAsRoot));
    let refused = phones.post(&phone, RUN, &json!({}));
    assert_eq!(code(&refused), (409, Some("runs_as_root")));
    *phones.stub.auto.junk_run.lock().unwrap() = Some(Ok(()));
    let started = phones.post(&phone, RUN, &json!({}));
    assert_eq!(
        started.0, 202,
        "the refusal gave the slot back: {started:?}"
    );
}

#[test]
fn the_view_carries_junk_flags_to_any_phone_and_the_rest_past_the_gate() {
    let ask = phones(keyed_as(PhoneCleanup::Ask));
    ask.set_config(|cleanup| {
        *cleanup = Cleanup {
            junk_every_minutes: 15,
            ..Cleanup::default()
        }
    });
    let phone = ask.pair();
    let (status, view) = ask.get(&phone, false);
    assert_eq!(status, 200);
    assert_eq!(
        view["junk"],
        json!({ "docker": false, "every_minutes": 15 })
    );

    let confirm = phones(keyed());
    let phone = confirm.pair();
    scheduled(&confirm);
    let (status, view) = confirm.get(&phone, true);
    assert_eq!(status, 200, "{view:?}");
    assert_eq!(view["junk"]["consent"]["schedule"], json!("on"));
    assert!(view["junk"]["history"].as_array().unwrap().is_empty());
    assert_eq!(view["junk"]["running"], json!(null));
}
