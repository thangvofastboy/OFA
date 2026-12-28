//! Settings > Clean up > Junk processes: turning the junk schedule or
//! Docker stopping on asks first and arms only what it listed, a turn-off
//! disarms, Docker waits for the schedule, and a flag nothing armed says so.
use super::cleanup_page::{click, draw, files, open, saved};
use super::*;
use crate::config::{Cleanup, JunkChange, JunkScopes};
use crate::housekeeping::state::{self, Consent};
use crate::settings_window::pages::cleanup::junk_schedule_minutes;
use std::path::Path;

fn consent(path: &Path) -> state::junk::JunkConsent {
    state::read_at(path).state.consent.processes
}

fn every(minutes: u64) -> Cleanup {
    Cleanup {
        junk_every_minutes: minutes,
        ..Cleanup::default()
    }
}

fn arm_schedule(path: &Path) {
    state::update_at(path, |state| {
        state.grant_junk(
            state::junk::JunkScope::Schedule,
            &state::Granter::Settings,
            chrono::Utc::now(),
        )
    })
    .unwrap()
    .unwrap();
}

fn confirm_of(view: &Entity<SettingsWindow>, cx: &mut VisualTestContext) -> Option<JunkScopes> {
    view.read_with(cx, |view, _| {
        view.cleanup.junk_pending.map(|pending| pending.confirm)
    })
}

#[test]
fn the_dropdown_offers_off_and_four_intervals() {
    assert_eq!(junk_schedule_minutes(0), Some(0));
    assert_eq!(junk_schedule_minutes(1), Some(15));
    assert_eq!(junk_schedule_minutes(4), Some(1440));
    assert_eq!(junk_schedule_minutes(5), None);
}

#[gpui::test]
fn turning_the_schedule_on_asks_first_and_cancel_writes_nothing(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&Cleanup::default());
    open(&view, &io, Cleanup::default(), cx);
    assert!(cx.debug_bounds("cleanup-junk-schedule").is_some());
    view.update(cx, |view, cx| {
        view.change_junk(JunkChange::EveryMinutes(15), cx)
    });
    draw(cx);
    assert_eq!(
        confirm_of(&view, cx),
        Some(JunkScopes {
            docker: false,
            schedule: true,
        })
    );
    assert!(cx.debug_bounds("cleanup-junk-confirm").is_some());
    assert_eq!(
        saved(&io),
        Cleanup::default(),
        "nothing saved before the confirm"
    );
    click("cleanup-junk-cancel", cx);
    assert_eq!(confirm_of(&view, cx), None);
    assert_eq!(saved(&io), Cleanup::default());
    assert!(!io.state.exists(), "no state written");
}

#[gpui::test]
fn the_confirm_writes_the_key_then_arms_the_schedule_only(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&Cleanup::default());
    open(&view, &io, Cleanup::default(), cx);
    view.update(cx, |view, cx| {
        view.change_junk(JunkChange::EveryMinutes(15), cx)
    });
    draw(cx);
    click("cleanup-junk-turn-on", cx);
    assert_eq!(saved(&io).junk_every_minutes, 15);
    let consent = consent(&io.state);
    assert!(consent.schedule.armed);
    assert!(consent.schedule.settings.is_some());
    assert_eq!(consent.docker, Consent::default(), "only what it listed");
    assert!(cx.debug_bounds("cleanup-junk-not-confirmed").is_none());
}

/// Docker stopping waits for the schedule, and then asks on its own.
#[gpui::test]
fn docker_waits_for_the_schedule_then_asks_and_arms(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&Cleanup::default());
    open(&view, &io, Cleanup::default(), cx);
    click("cleanup-junk-docker-toggle", cx);
    assert_eq!(confirm_of(&view, cx), None, "the schedule is off");
    assert!(!saved(&io).junk_docker);

    let (io, _dir) = files(&every(60));
    arm_schedule(&io.state);
    open(&view, &io, every(60), cx);
    click("cleanup-junk-docker-toggle", cx);
    assert_eq!(
        confirm_of(&view, cx),
        Some(JunkScopes {
            docker: true,
            schedule: false,
        })
    );
    click("cleanup-junk-turn-on", cx);
    assert!(saved(&io).junk_docker);
    assert!(consent(&io.state).docker.armed);
}

#[gpui::test]
fn turning_the_schedule_off_disarms_and_keeps_the_stamp(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&every(15));
    arm_schedule(&io.state);
    open(&view, &io, every(15), cx);
    view.update(cx, |view, cx| {
        view.change_junk(JunkChange::EveryMinutes(0), cx)
    });
    cx.run_until_parked();
    assert_eq!(confirm_of(&view, cx), None, "a turn-off never asks");
    assert_eq!(saved(&io).junk_every_minutes, 0);
    let consent = consent(&io.state);
    assert!(!consent.schedule.armed);
    assert!(consent.schedule.settings.is_some());
}

#[gpui::test]
fn a_schedule_on_but_unarmed_says_so_and_its_confirm_arms_it(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&every(15));
    open(&view, &io, every(15), cx);
    assert!(cx.debug_bounds("cleanup-junk-not-confirmed").is_some());
    click("cleanup-junk-not-confirmed-confirm", cx);
    assert_eq!(
        confirm_of(&view, cx),
        Some(JunkScopes {
            docker: false,
            schedule: true,
        })
    );
    click("cleanup-junk-turn-on", cx);
    assert!(consent(&io.state).schedule.armed);
    assert_eq!(saved(&io), every(15), "the config was already as asked");
    assert!(cx.debug_bounds("cleanup-junk-not-confirmed").is_none());
}

/// A file clean up write also disarms a junk scope the config has off, so
/// a stale arm never outlives its key.
#[gpui::test]
fn a_file_clean_up_write_disarms_a_junk_scope_turned_off(cx: &mut TestAppContext) {
    let (view, cx) = cx.add_window_view(skill_fixture);
    let (io, _dir) = files(&Cleanup::default());
    arm_schedule(&io.state);
    open(&view, &io, Cleanup::default(), cx);
    click("cleanup-after-scan-toggle", cx);
    click("cleanup-confirm-yes", cx);
    let consent = consent(&io.state);
    assert!(!consent.schedule.armed, "the junk key is off");
    assert!(consent.schedule.settings.is_some(), "the stamp is kept");
}
