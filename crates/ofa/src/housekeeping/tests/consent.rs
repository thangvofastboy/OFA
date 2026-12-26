//! Consent: a flag acts only when armed; Settings and a phone arm; every
//! turn-off disarms and keeps the stamps; a phone skips its confirm only
//! with its own stamp; SSH devices are confirmed in Settings only.
use super::*;
use crate::{
    config::{AutoScopes, Cleanup},
    housekeeping::state::{Granter, PhoneTurnOn, Scope, State},
};

/// The effective scopes of a `[cleanup]` table.
fn scopes(text: &str) -> AutoScopes {
    toml::from_str::<Cleanup>(text).unwrap().auto_scopes()
}

const SCHEDULE: AutoScopes = AutoScopes {
    after_scan: false,
    schedule: true,
    ssh: false,
};

#[test]
fn a_flag_on_but_not_armed_does_nothing() {
    let state = State::default();
    let on = scopes("auto_every_hours = 24\nauto_after_scan = true\n");
    assert_eq!(state.active(on), AutoScopes::default());
    assert_eq!(state.not_confirmed(on), on);
}

#[test]
fn settings_arms_what_it_confirms_and_only_that() {
    let mut state = State::default();
    state.grant_settings(SCHEDULE, at(0));
    let both = scopes("auto_every_hours = 24\nauto_after_scan = true\n");
    // Adding a scope needs its own confirm.
    assert_eq!(state.active(both), SCHEDULE);
    assert!(state.not_confirmed(both).after_scan);
    assert_eq!(state.consent.files.schedule.settings, Some(at(0)));
}

#[test]
fn every_turn_off_disarms_and_keeps_the_stamps() {
    let mut state = State::default();
    state.grant_settings(SCHEDULE, at(0));
    // The loop sees the flag off after a hand edit or `ofa config set`.
    assert!(state.follow_config(scopes("auto_every_hours = 0\n")));
    assert!(!state.consent.files.schedule.armed);
    assert_eq!(state.consent.files.schedule.settings, Some(at(0)));
    // Back on by hand: still nothing until confirmed again.
    let on = scopes("auto_every_hours = 24\n");
    assert!(!state.follow_config(on));
    assert_eq!(state.active(on), AutoScopes::default());
    assert_eq!(state.to_confirm(on, on), SCHEDULE);
}

#[test]
fn an_interval_change_keeps_the_schedule_armed() {
    let mut state = State::default();
    state.grant_settings(SCHEDULE, at(0));
    let before = scopes("auto_every_hours = 24\n");
    let after = scopes("auto_every_hours = 72\nauto_delay_secs = 120\nauto_max_gib = 10\n");
    assert!(!state.follow_config(after));
    assert_eq!(state.to_confirm(before, after), AutoScopes::default());
    assert_eq!(state.active(after), SCHEDULE);
}

#[test]
fn ssh_set_while_nothing_was_on_is_confirmed_with_the_first_scope() {
    let mut state = State::default();
    // `ofa config set cleanup.auto_ssh true` while nothing ran: allowed,
    // and it asks for nothing yet.
    let before = scopes("auto_ssh = true\n");
    assert_eq!(before, AutoScopes::default());
    assert!(!state.follow_config(before));
    // Settings turns the schedule on: the whole scopes are compared, so
    // SSH devices are asked about too, and both are armed on confirm.
    let after = scopes("auto_ssh = true\nauto_every_hours = 24\n");
    let asked = state.to_confirm(before, after);
    assert_eq!(
        asked,
        AutoScopes {
            after_scan: false,
            schedule: true,
            ssh: true,
        }
    );
    state.grant_settings(asked, at(1));
    assert_eq!(state.active(after), asked);
}

#[test]
fn a_phone_arming_the_schedule_never_arms_ssh() {
    let mut state = State::default();
    state
        .grant(Scope::Schedule, &Granter::Phone("pixel-1".into()), at(0))
        .unwrap();
    let after = scopes("auto_ssh = true\nauto_every_hours = 24\n");
    assert_eq!(state.active(after), SCHEDULE);
    assert!(state.not_confirmed(after).ssh);
}

#[test]
fn a_phone_skips_its_confirm_only_with_its_own_stamp() {
    let mut state = State::default();
    // A Settings stamp does not count for a phone.
    state.grant_settings(SCHEDULE, at(0));
    state.follow_config(AutoScopes::default());
    assert_eq!(
        state.phone_turn_on(Scope::Schedule, "pixel-1").unwrap(),
        PhoneTurnOn::NeedsConfirm
    );
    state
        .grant(Scope::Schedule, &Granter::Phone("pixel-1".into()), at(1))
        .unwrap();
    assert!(state.consent.files.schedule.armed);
    // Off, then on again from the same phone, renamed or not: by its id.
    state.follow_config(AutoScopes::default());
    assert_eq!(
        state.phone_turn_on(Scope::Schedule, "pixel-1").unwrap(),
        PhoneTurnOn::Armed
    );
    assert!(state.consent.files.schedule.armed);
    // Another device, even one with the same name, confirms once too.
    state.follow_config(AutoScopes::default());
    assert_eq!(
        state.phone_turn_on(Scope::Schedule, "pixel-2").unwrap(),
        PhoneTurnOn::NeedsConfirm
    );
    assert!(!state.consent.files.schedule.armed);
}

#[test]
fn ssh_devices_are_confirmed_in_settings_only() {
    let mut state = State::default();
    let phone = Granter::Phone("pixel-1".into());
    assert!(matches!(
        state.grant(Scope::Ssh, &phone, at(0)),
        Err(Error::SshSettingsOnly)
    ));
    assert!(matches!(
        state.phone_turn_on(Scope::Ssh, "pixel-1"),
        Err(Error::SshSettingsOnly)
    ));
    assert!(!state.consent.files.ssh.armed);
    state.grant(Scope::Ssh, &Granter::Settings, at(0)).unwrap();
    assert!(state.consent.files.ssh.armed);
}
