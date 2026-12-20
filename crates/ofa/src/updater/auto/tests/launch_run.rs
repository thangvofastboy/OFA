//! The launch run is bounded in time, so a slow download never restarts the
//! app once the user is at work.
use super::*;
use core::prelude::v1::test;
use std::time::{Duration, Instant};

#[test]
fn the_launch_run_ends_at_its_deadline_and_a_late_ready_waits_for_a_click() {
    let mut updater = Updater::default();
    updater.auto = true;
    updater.launch = Some(Instant::now() + Duration::from_secs(600));
    updater.poll();
    assert!(updater.launching(), "before the deadline it carries on");

    updater.launch = Some(Instant::now() - Duration::from_secs(1));
    updater.poll();
    assert!(!updater.launching());
    let ready = State::Ready {
        version: "9.9.9".into(),
    };
    assert_eq!(step(&ready, updater.launching()), None);
    // A download finishing after the deadline is reported, not installed.
    updater.set_state(ready);
    assert!(updater.settled());
    let downloading = State::Downloading {
        received: 2,
        total: 2,
    };
    assert_eq!(
        updater.notice(&downloading, true),
        Some(crate::updater::UpdateNotice::Ready)
    );
}
