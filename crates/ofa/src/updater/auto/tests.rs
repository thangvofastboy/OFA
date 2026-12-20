use super::*;
use core::prelude::v1::test;

mod launch_run;

#[test]
fn the_launch_check_carries_on_to_a_restart_and_later_ones_only_download() {
    let available = State::Available {
        version: "9.9.9".into(),
        notes: String::new(),
    };
    let ready = State::Ready {
        version: "9.9.9".into(),
    };
    let restart = State::Restart {
        version: "9.9.9".into(),
    };
    assert_eq!(step(&available, true), Some(Step::Download));
    assert_eq!(step(&ready, true), Some(Step::Install));
    assert_eq!(step(&restart, true), Some(Step::Restart));
    let brew = State::Homebrew {
        version: "9.9.9".into(),
        notes: String::new(),
    };
    assert_eq!(step(&brew, true), Some(Step::Upgrade));
    // After launch an update is fetched but never installed on its own.
    assert_eq!(step(&available, false), Some(Step::Download));
    assert_eq!(step(&ready, false), None);
    assert_eq!(step(&restart, false), None);
    assert_eq!(step(&brew, false), None);
    assert_eq!(step(&State::Current, true), None);
}

#[test]
fn nothing_newer_or_a_failure_ends_the_launch_run() {
    assert!(ends_launch(&State::Current));
    assert!(ends_launch(&State::Error("offline".into())));
    assert!(!ends_launch(&State::Checking));
    assert!(!ends_launch(&State::Downloading {
        received: 1,
        total: 2
    }));
}
