#![allow(clippy::unwrap_used)]

use super::*;

mod battery;

#[test]
fn every_profile_round_trips_through_its_code_and_key() {
    for profile in Profile::ALL {
        assert_eq!(Profile::from_code(profile.code()), profile);
        let parsed: Profile = toml::from_str(&format!("p = \"{}\"", profile.key()))
            .map(|table: std::collections::HashMap<String, Profile>| table["p"])
            .unwrap();
        assert_eq!(parsed, profile);
    }
    assert_eq!(Profile::default(), Profile::Balanced);
}

#[test]
fn power_saver_slows_probes_and_stops_effects() {
    assert!(Profile::Balanced.effects());
    assert!(Profile::Performance.effects());
    assert!(!Profile::Saver.effects());
    assert!(Profile::Saver.slowdown() > Profile::Balanced.slowdown());
    assert!(Profile::Saver.tick() > Profile::Balanced.tick());
    assert!(Profile::Balanced.tick() > Profile::Performance.tick());
}

#[test]
fn a_profile_stretches_a_wait() {
    let wait = Duration::from_secs(5);
    assert_eq!(Profile::Saver.scale(wait), Duration::from_secs(20));
    assert_eq!(Profile::Balanced.scale(wait), wait);
    assert_eq!(Profile::Performance.scale(wait), wait);
}

/// The active profile is process-wide, so tests that run beside this one see
/// it: it only ever sets the default.
#[test]
fn the_active_profile_is_the_one_set() {
    set(Profile::Balanced);
    assert_eq!(profile(), Profile::Balanced);
    assert_eq!(scale(Duration::from_secs(5)), Duration::from_secs(5));
    assert!(effects());
}

#[test]
fn a_window_behind_the_others_ticks_at_power_savers_pace() {
    for profile in Profile::ALL {
        assert_eq!(profile.window_tick(true), profile.tick());
        assert_eq!(profile.window_tick(false), Profile::Saver.tick());
    }
}

#[test]
fn on_screen_probes_slow_down_while_the_app_is_behind() {
    let base = Duration::from_secs(2);
    assert_eq!(unseen(Profile::Balanced, true, base), base);
    assert_eq!(unseen(Profile::Balanced, false, base), base * 4);
    // Power saver and being behind both apply.
    assert_eq!(unseen(Profile::Saver, false, base), base * 16);
}
