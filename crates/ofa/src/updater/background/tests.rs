use super::*;

fn available() -> State {
    State::Available {
        version: "2.0.0".into(),
        notes: String::new(),
    }
}

fn ready() -> State {
    State::Ready {
        version: "2.0.0".into(),
    }
}

fn homebrew() -> State {
    State::Homebrew {
        version: "2.0.0".into(),
        notes: String::new(),
    }
}

fn restart() -> State {
    State::Restart {
        version: "2.0.0".into(),
    }
}

fn busy_states() -> Vec<State> {
    vec![
        State::Checking,
        State::Downloading {
            received: 1,
            total: 2,
        },
        State::Installing,
        State::Upgrading {
            detail: "==> Upgrading".into(),
        },
        State::Cancelling,
        State::Restarting,
    ]
}

fn resting_states() -> Vec<State> {
    vec![
        State::Disabled("no key".into()),
        State::Idle,
        State::Current,
        available(),
        ready(),
        homebrew(),
        restart(),
        State::Error("offline".into()),
    ]
}

#[test]
fn running_is_exactly_the_busy_worker_states() {
    for state in busy_states() {
        assert!(running(&state), "{state:?}");
        assert!(state.busy(), "{state:?}");
    }
    for state in resting_states() {
        assert!(!running(&state), "{state:?}");
        assert!(!state.busy(), "{state:?}");
    }
}

#[test]
fn a_running_state_never_settles() {
    for state in busy_states() {
        for (auto, launch) in [(false, false), (false, true), (true, false), (true, true)] {
            assert!(!settled(&state, auto, launch), "{state:?} {auto} {launch}");
        }
    }
}

#[test]
fn without_auto_every_resting_state_settles() {
    for state in resting_states() {
        for launch in [false, true] {
            assert!(settled(&state, false, launch), "{state:?} {launch}");
        }
    }
}

#[test]
fn auto_keeps_a_run_going_while_it_has_a_next_step() {
    // Automatic updating presses Download whenever an offer appears.
    for launch in [false, true] {
        assert!(!settled(&available(), true, launch));
    }
    // At launch it carries on through install and restart.
    for state in [ready(), homebrew(), restart()] {
        assert!(!settled(&state, true, true), "{state:?}");
        assert!(settled(&state, true, false), "{state:?}");
    }
    for state in [
        State::Disabled("no key".into()),
        State::Idle,
        State::Current,
        State::Error("offline".into()),
    ] {
        for launch in [false, true] {
            assert!(settled(&state, true, launch), "{state:?} {launch}");
        }
    }
}

#[test]
fn a_backgrounded_run_that_comes_to_rest_says_how_it_ended() {
    let cases = [
        (
            State::Checking,
            available(),
            Some(UpdateNotice::Available("2.0.0".into())),
        ),
        (
            State::Downloading {
                received: 2,
                total: 2,
            },
            ready(),
            Some(UpdateNotice::Ready),
        ),
        (State::Checking, homebrew(), Some(UpdateNotice::Homebrew)),
        (
            State::Upgrading {
                detail: String::new(),
            },
            restart(),
            Some(UpdateNotice::Restart),
        ),
        (
            State::Checking,
            State::Current,
            Some(UpdateNotice::UpToDate),
        ),
        (State::Checking, State::Idle, Some(UpdateNotice::UpToDate)),
        (State::Cancelling, State::Idle, None),
        (
            State::Downloading {
                received: 0,
                total: 0,
            },
            State::Error("offline".into()),
            Some(UpdateNotice::Failed("offline".into())),
        ),
        (State::Checking, State::Disabled("gone".into()), None),
    ];
    for (previous, state, expected) in cases {
        assert_eq!(
            update_notice(&previous, &state, false, false, false, true),
            expected,
            "{previous:?} -> {state:?}"
        );
    }
}

#[test]
fn only_a_backgrounded_run_that_just_settled_gets_a_notice() {
    // Not sent to the background: as quiet as before.
    assert_eq!(
        update_notice(
            &State::Checking,
            &State::Current,
            false,
            false,
            false,
            false
        ),
        None
    );
    // Still going.
    assert_eq!(
        update_notice(
            &State::Checking,
            &State::Installing,
            false,
            false,
            false,
            true
        ),
        None
    );
    // Already at rest before: no transition to report.
    assert_eq!(
        update_notice(&State::Current, &State::Current, false, false, false, true),
        None
    );
    // Restarting ends the app, so it never settles into a notice.
    assert_eq!(
        update_notice(&restart(), &State::Restarting, false, false, false, true),
        None
    );
}

#[test]
fn auto_reports_only_where_it_stops() {
    // Auto presses Download on an offer, so the offer is not an ending.
    assert_eq!(
        update_notice(&State::Checking, &available(), true, false, false, true),
        None
    );
    // An hourly download stops at Ready.
    assert_eq!(
        update_notice(
            &State::Downloading {
                received: 2,
                total: 2
            },
            &ready(),
            true,
            false,
            false,
            true
        ),
        Some(UpdateNotice::Ready)
    );
    // The launch run carries on through Ready to install.
    assert_eq!(
        update_notice(
            &State::Downloading {
                received: 2,
                total: 2
            },
            &ready(),
            true,
            true,
            false,
            true
        ),
        None
    );
    assert_eq!(
        update_notice(&State::Checking, &State::Current, true, true, false, true),
        Some(UpdateNotice::UpToDate)
    );
}

#[test]
fn the_updater_answers_for_its_own_state() {
    let mut updater = Updater::default();
    assert!(updater.settled());
    updater.set_state(State::Checking);
    assert!(!updater.settled());
    updater.set_auto(true);
    updater.set_state(available());
    assert!(!updater.settled());
    assert_eq!(updater.notice(&State::Checking, true), None);
    updater.set_auto(false);
    assert!(updater.settled());
    assert_eq!(
        updater.notice(&State::Checking, true),
        Some(UpdateNotice::Available("2.0.0".into()))
    );
}

#[test]
fn a_step_auto_already_pressed_leaves_the_run_at_rest() {
    // The press did not take (the worker was full, or the same offer came
    // back after a failure): auto will not press again, so the run is over.
    let mut updater = Updater::default();
    updater.set_auto(true);
    updater.set_state(available());
    assert!(!updater.settled());
    updater.set_auto_pressed();
    assert!(updater.settled());
    assert_eq!(
        updater.notice(&State::Checking, true),
        Some(UpdateNotice::Available("2.0.0".into()))
    );
    assert_eq!(
        update_notice(&State::Checking, &available(), true, false, true, true),
        Some(UpdateNotice::Available("2.0.0".into()))
    );
}
