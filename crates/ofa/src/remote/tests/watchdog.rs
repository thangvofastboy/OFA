// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86:
// crates/sheprd-gpui/src/remote/supervisor/tests/heal.rs.
// Changes: OFA's probe outcomes and give-up step in place of the daemon reconcile kinds.
//! The phone server's watchdog: three misses restart it, restarts back off
//! and stop after a bound, a healthy look resets everything, and pairing or
//! a failed save pauses it. The probe is tried against real sockets.
use crate::remote::watchdog::{
    INTERVAL, MAX_ATTEMPTS, MISSES, Probe, Step, Watchdog, answers, backoff,
};
use std::{
    io::{Read, Write},
    net::TcpListener,
    time::Duration,
};

fn misses_until_restart(watchdog: &mut Watchdog) -> Step {
    for _ in 1..MISSES {
        assert_eq!(watchdog.observe(Probe::Missed), Step::Wait(INTERVAL));
    }
    watchdog.observe(Probe::Missed)
}

#[test]
fn three_misses_in_a_row_restart() {
    let mut watchdog = Watchdog::default();
    assert_eq!(
        misses_until_restart(&mut watchdog),
        Step::Restart {
            attempt: 1,
            then: Duration::from_secs(5)
        }
    );
}

#[test]
fn a_healthy_look_between_misses_starts_the_count_again() {
    let mut watchdog = Watchdog::default();
    watchdog.observe(Probe::Missed);
    watchdog.observe(Probe::Missed);
    assert_eq!(watchdog.observe(Probe::Healthy), Step::Wait(INTERVAL));
    assert!(matches!(
        misses_until_restart(&mut watchdog),
        Step::Restart { attempt: 1, .. }
    ));
}

#[test]
fn restarts_back_off_up_to_a_minute_then_give_up() {
    let mut watchdog = Watchdog::default();
    let mut waits = vec![misses_until_restart(&mut watchdog)];
    // Once restarting, each miss after the backoff restarts again.
    for _ in 1..MAX_ATTEMPTS {
        waits.push(watchdog.observe(Probe::Missed));
    }
    let waits: Vec<u64> = waits
        .into_iter()
        .map(|step| match step {
            Step::Restart { then, .. } => then.as_secs(),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(waits, [5, 10, 20, 40, 60, 60]);
    assert_eq!(watchdog.observe(Probe::Missed), Step::GiveUp);
    // Given up, it stays quiet rather than fighting for a taken port.
    for _ in 0..10 {
        assert_eq!(watchdog.observe(Probe::Missed), Step::Wait(INTERVAL));
    }
}

#[test]
fn a_healthy_look_resets_the_backoff() {
    let mut watchdog = Watchdog::default();
    misses_until_restart(&mut watchdog);
    watchdog.observe(Probe::Missed);
    assert_eq!(watchdog.observe(Probe::Healthy), Step::Wait(INTERVAL));
    assert!(matches!(
        misses_until_restart(&mut watchdog),
        Step::Restart { attempt: 1, .. }
    ));
}

#[test]
fn pairing_or_a_failed_save_never_restarts() {
    let mut watchdog = Watchdog::default();
    watchdog.observe(Probe::Missed);
    watchdog.observe(Probe::Missed);
    for _ in 0..10 {
        assert_eq!(watchdog.observe(Probe::Paused), Step::Wait(INTERVAL));
    }
    // The misses before the pause no longer count.
    assert_eq!(watchdog.observe(Probe::Missed), Step::Wait(INTERVAL));
}

#[test]
fn turning_it_off_clears_a_give_up() {
    let mut watchdog = Watchdog::default();
    misses_until_restart(&mut watchdog);
    for _ in 1..=MAX_ATTEMPTS {
        watchdog.observe(Probe::Missed);
    }
    assert_eq!(watchdog.observe(Probe::Off), Step::Wait(INTERVAL));
    assert!(matches!(
        misses_until_restart(&mut watchdog),
        Step::Restart { attempt: 1, .. }
    ));
}

#[test]
fn the_backoff_is_bounded_for_any_attempt() {
    assert_eq!(backoff(1), Duration::from_secs(5));
    assert_eq!(backoff(4), Duration::from_secs(40));
    assert_eq!(backoff(5), Duration::from_secs(60));
    assert_eq!(backoff(u32::MAX), Duration::from_secs(60));
}

#[test]
fn the_probe_hears_an_http_answer_and_nothing_else() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut request = [0; 64];
        let read = stream.read(&mut request).unwrap();
        stream.write_all(b"HTTP/1.1 200 OK\r\n\r\n").unwrap();
        String::from_utf8_lossy(&request[..read]).into_owned()
    });
    assert!(answers(address));
    // The page needs no token, so a probe never counts toward the lockout.
    assert!(server.join().unwrap().starts_with("GET / HTTP/1.1\r\n"));

    let silent = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = silent.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = silent.accept().unwrap();
        stream.write_all(b"SSH-2.0-x\r\n").unwrap();
    });
    assert!(!answers(address));
    server.join().unwrap();

    let closed = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = closed.local_addr().unwrap();
    drop(closed);
    assert!(!answers(address));
}
