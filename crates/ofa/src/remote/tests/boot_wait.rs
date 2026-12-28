//! At boot the address remote control binds may not exist yet: the app
//! keeps trying, backing off to a cap, until the tailnet or LAN is up. Only
//! a missing address waits; any other bind failure fails at once.

use crate::remote::{
    Error,
    boot_wait::{FIRST_WAIT, MAX_WAIT, Outcome, delay, resume, retry, waiting},
    config::Settings,
    devices::Store,
    pump::Remote,
};
use std::{
    cell::Cell,
    error::Error as _,
    io,
    net::{IpAddr, Ipv4Addr, SocketAddr},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

/// TEST-NET-1 (RFC 5737): never on any interface, so binding it fails the
/// way a tailnet address does before `tailscaled` is up.
const ABSENT: IpAddr = IpAddr::V4(Ipv4Addr::new(192, 0, 2, 1));

fn bind_error(kind: io::ErrorKind) -> Error {
    Error::Bind {
        addr: SocketAddr::new(ABSENT, 8787),
        source: io::Error::from(kind),
    }
}

#[test]
fn the_first_retry_waits_the_first_step_and_each_after_doubles_to_the_cap() {
    assert_eq!(delay(1), FIRST_WAIT);
    assert_eq!(delay(2), FIRST_WAIT * 2);
    let mut previous = Duration::ZERO;
    for attempt in 1..=64 {
        let step = delay(attempt);
        assert!(
            step >= previous,
            "attempt {attempt} waited less than before"
        );
        assert!(step <= MAX_WAIT, "attempt {attempt} waited past the cap");
        previous = step;
    }
    assert_eq!(previous, MAX_WAIT);
    // Never overflows, whatever the count.
    assert_eq!(delay(u32::MAX), MAX_WAIT);
    assert_eq!(delay(0), FIRST_WAIT);
}

#[test]
fn only_a_missing_address_waits() {
    let Ok(crate::startup::Error::WaitingForAddress { addr, source }) =
        waiting(bind_error(io::ErrorKind::AddrNotAvailable))
    else {
        panic!("a missing address must wait");
    };
    assert_eq!(addr, SocketAddr::new(ABSENT, 8787));
    assert_eq!(source.kind(), io::ErrorKind::AddrNotAvailable);
    for kind in [
        io::ErrorKind::AddrInUse,
        io::ErrorKind::PermissionDenied,
        io::ErrorKind::Other,
    ] {
        assert!(
            matches!(waiting(bind_error(kind)), Err(Error::Bind { source, .. }) if source.kind() == kind),
            "{kind:?} must fail at once, unchanged"
        );
    }
    assert!(matches!(waiting(Error::BadSecret), Err(Error::BadSecret)));
}

#[cfg(unix)]
#[test]
fn binding_an_address_this_computer_lacks_is_one_that_waits() {
    let error = crate::remote::http::bind(SocketAddr::new(ABSENT, 0)).unwrap_err();
    assert!(
        waiting(error).is_ok(),
        "an absent address must be told apart"
    );
}

#[test]
fn the_waiting_error_keeps_its_cause_up_to_the_root_error() {
    let Ok(startup) = waiting(bind_error(io::ErrorKind::AddrNotAvailable)) else {
        panic!("a missing address must wait");
    };
    assert_eq!(
        startup.to_string(),
        "Waiting for 192.0.2.1:8787 to come up on this computer"
    );
    let remote = Error::from(startup);
    assert!(matches!(&remote, Error::Startup(_)));
    let cause = remote
        .source()
        .and_then(|source| source.downcast_ref::<io::Error>())
        .map(io::Error::kind);
    assert_eq!(cause, Some(io::ErrorKind::AddrNotAvailable));
    let Ok(startup) = waiting(bind_error(io::ErrorKind::AddrNotAvailable)) else {
        panic!("a missing address must wait");
    };
    assert!(matches!(
        crate::Error::from(startup),
        crate::Error::Startup(_)
    ));
}

/// Counts the attempts `retry` makes, answering `outcome` to each.
fn counting(
    cx: &mut gpui::TestAppContext,
    outcome: impl Fn(u32) -> Outcome + 'static,
) -> Rc<Cell<u32>> {
    let calls = Rc::new(Cell::new(0));
    let counted = calls.clone();
    cx.update(|cx| {
        retry(cx, move |_| {
            counted.set(counted.get() + 1);
            outcome(counted.get())
        });
    });
    cx.run_until_parked();
    calls
}

fn advance(cx: &mut gpui::TestAppContext, by: Duration) {
    cx.executor().advance_clock(by);
    cx.run_until_parked();
}

#[gpui::test]
fn each_retry_waits_its_backoff_first(cx: &mut gpui::TestAppContext) {
    let calls = counting(cx, |_| Outcome::Retry);
    assert_eq!(calls.get(), 0, "tried before the first wait");
    advance(cx, FIRST_WAIT - Duration::from_millis(1));
    assert_eq!(calls.get(), 0, "tried before the first wait ended");
    advance(cx, Duration::from_millis(1));
    assert_eq!(calls.get(), 1);
    advance(cx, delay(2) - Duration::from_millis(1));
    assert_eq!(calls.get(), 1, "the second wait did not back off");
    advance(cx, Duration::from_millis(1));
    assert_eq!(calls.get(), 2);
}

#[gpui::test]
fn the_wait_keeps_trying_at_the_cap_until_the_address_comes(cx: &mut gpui::TestAppContext) {
    let calls = counting(cx, |_| Outcome::Retry);
    let mut attempt = 0;
    while delay(attempt + 1) < MAX_WAIT {
        attempt += 1;
        advance(cx, delay(attempt));
    }
    // Far past any boot: it still tries, once per capped step.
    for _ in 0..50 {
        let before = calls.get();
        advance(cx, MAX_WAIT);
        assert_eq!(calls.get(), before + 1);
    }
}

#[gpui::test]
fn the_wait_ends_once_an_attempt_is_done(cx: &mut gpui::TestAppContext) {
    let calls = counting(cx, |count| {
        if count == 2 {
            Outcome::Done
        } else {
            Outcome::Retry
        }
    });
    advance(cx, delay(1));
    advance(cx, delay(2));
    assert_eq!(calls.get(), 2);
    advance(cx, MAX_WAIT * 4);
    assert_eq!(calls.get(), 2, "tried again after it was done");
}

#[gpui::test]
fn a_newer_wait_replaces_the_pending_one(cx: &mut gpui::TestAppContext) {
    let first = counting(cx, |_| Outcome::Retry);
    advance(cx, delay(1));
    assert_eq!(first.get(), 1);
    // The watchdog's restart starts the listener again while it waits.
    let second = counting(cx, |_| Outcome::Retry);
    advance(cx, MAX_WAIT * 4);
    assert_eq!(first.get(), 1, "the replaced wait kept trying");
    assert!(second.get() > 0, "the newer wait never tried");
}

fn remote(settings: &Settings, generation: u64, store: Arc<Store>) -> Remote {
    Remote {
        apply_failed: false,
        error: Some("Waiting for the address".into()),
        generation,
        path: None,
        peer_confirmed: false,
        running: None,
        settings: settings.clone(),
        store,
    }
}

fn enabled(bind: IpAddr) -> Settings {
    Settings {
        bind,
        enabled: true,
        port: 0,
        ..Settings::default()
    }
}

#[gpui::test]
fn a_late_bind_serves_and_clears_the_waiting_error(cx: &mut gpui::TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let settings = enabled(IpAddr::V4(Ipv4Addr::LOCALHOST));
    cx.update(|cx| {
        cx.set_global(remote(&settings, 3, store.clone()));
        assert_eq!(resume(&settings, false, &store, 3, cx), Outcome::Done);
        let remote = cx.global::<Remote>();
        assert!(remote.error.is_none(), "{:?}", remote.error);
        assert!(
            remote
                .running
                .as_ref()
                .is_some_and(|running| running.serving())
        );
    });
}

#[gpui::test]
fn an_address_still_missing_keeps_waiting(cx: &mut gpui::TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let settings = enabled(ABSENT);
    cx.update(|cx| {
        cx.set_global(remote(&settings, 0, store.clone()));
        assert_eq!(resume(&settings, false, &store, 0, cx), Outcome::Retry);
        let remote = cx.global::<Remote>();
        assert!(remote.running.is_none());
        assert!(remote.error.is_some());
    });
}

#[gpui::test]
fn a_settings_change_ends_the_wait(cx: &mut gpui::TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let settings = enabled(IpAddr::V4(Ipv4Addr::LOCALHOST));
    cx.update(|cx| {
        // The wait began at generation 0; the user changed the settings since.
        cx.set_global(remote(&settings, 1, store.clone()));
        assert_eq!(resume(&settings, false, &store, 0, cx), Outcome::Done);
        let state = cx.global::<Remote>();
        assert!(state.running.is_none(), "a superseded wait bound anyway");
        assert_eq!(state.error.as_deref(), Some("Waiting for the address"));
        // Turned off since: nothing to wait for either.
        let off = Settings {
            enabled: false,
            ..settings.clone()
        };
        cx.set_global(remote(&off, 0, store.clone()));
        assert_eq!(resume(&settings, false, &store, 0, cx), Outcome::Done);
        assert!(cx.global::<Remote>().running.is_none());
    });
}

#[gpui::test]
fn a_wait_with_no_remote_state_ends(cx: &mut gpui::TestAppContext) {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open(Some(dir.path().to_owned())));
    let settings = enabled(IpAddr::V4(Ipv4Addr::LOCALHOST));
    cx.update(|cx| {
        assert_eq!(resume(&settings, false, &store, 0, cx), Outcome::Done);
    });
}
