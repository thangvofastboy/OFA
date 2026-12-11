#![allow(clippy::unwrap_used)]

use crate::remote::watchdog::{
    Action, BASE_BACKOFF, FAIL_THRESHOLD, GRACE_PERIOD, MAX_BACKOFF, MAX_RESTARTS, Watchdog, probe,
};
use std::{
    io::{Read, Write},
    net::TcpListener,
    time::{Duration, Instant},
};

#[test]
fn grace_period_ignores_initial_misses() {
    let t0 = Instant::now();
    let mut wd = Watchdog::new(t0);
    for step in 1..=5 {
        assert_eq!(
            wd.observe(
                false,
                false,
                t0 + GRACE_PERIOD - Duration::from_millis(step)
            ),
            Action::Keep
        );
    }
    let after_grace = t0 + GRACE_PERIOD + Duration::from_secs(1);
    for _ in 0..(FAIL_THRESHOLD - 1) {
        assert_eq!(wd.observe(false, false, after_grace), Action::Keep);
    }
    assert_eq!(
        wd.observe(false, false, after_grace + Duration::from_secs(1)),
        Action::Restart { attempt: 1 }
    );
}

#[test]
fn paused_panel_suppresses_misses_and_healthy_resets_counters() {
    let t0 = Instant::now();
    let mut wd = Watchdog::new(t0);
    let t = t0 + GRACE_PERIOD + Duration::from_secs(10);

    assert_eq!(wd.observe(false, false, t), Action::Keep);
    assert_eq!(
        wd.observe(false, false, t + Duration::from_secs(1)),
        Action::Keep
    );
    assert_eq!(
        wd.observe(false, true, t + Duration::from_secs(2)),
        Action::Keep
    );
    // Miss count reset while paused, so another 3 misses are needed.
    assert_eq!(
        wd.observe(false, false, t + Duration::from_secs(3)),
        Action::Keep
    );
    assert_eq!(
        wd.observe(false, false, t + Duration::from_secs(4)),
        Action::Keep
    );
    assert_eq!(
        wd.observe(false, false, t + Duration::from_secs(5)),
        Action::Restart { attempt: 1 }
    );

    // Healthy probe after grace resets restarts & misses back to zero.
    let recovered = t + Duration::from_secs(20);
    assert_eq!(wd.observe(true, false, recovered), Action::Keep);
    for i in 1..FAIL_THRESHOLD {
        assert_eq!(
            wd.observe(
                false,
                false,
                recovered + GRACE_PERIOD + Duration::from_secs(i as u64)
            ),
            Action::Keep
        );
    }
    assert_eq!(
        wd.observe(
            false,
            false,
            recovered + GRACE_PERIOD + Duration::from_secs(FAIL_THRESHOLD as u64)
        ),
        Action::Restart { attempt: 1 }
    );
}

#[test]
fn exponential_backoff_and_give_up_after_max_restarts() {
    assert_eq!(Watchdog::backoff_for(1), BASE_BACKOFF);
    assert_eq!(Watchdog::backoff_for(2), BASE_BACKOFF * 2);
    assert_eq!(Watchdog::backoff_for(3), BASE_BACKOFF * 4);
    assert_eq!(Watchdog::backoff_for(4), BASE_BACKOFF * 8);
    assert_eq!(Watchdog::backoff_for(5), MAX_BACKOFF);

    let mut now = Instant::now();
    let mut wd = Watchdog::new(now);

    for attempt in 1..=MAX_RESTARTS {
        let wait = if attempt == 1 {
            GRACE_PERIOD + Duration::from_secs(1)
        } else {
            Watchdog::backoff_for(attempt - 1)
                .max(GRACE_PERIOD)
                .saturating_add(Duration::from_secs(1))
        };
        now += wait;
        for _ in 1..FAIL_THRESHOLD {
            assert_eq!(wd.observe(false, false, now), Action::Keep);
        }
        assert_eq!(wd.observe(false, false, now), Action::Restart { attempt });
    }

    now += MAX_BACKOFF + Duration::from_secs(1);
    for _ in 1..FAIL_THRESHOLD {
        assert_eq!(wd.observe(false, false, now), Action::Keep);
    }
    assert_eq!(wd.observe(false, false, now), Action::GiveUp);
}

#[test]
fn probe_succeeds_against_http_listener_and_fails_when_closed() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let server = std::thread::spawn(move || {
        if let Ok((mut stream, _)) = listener.accept() {
            let mut buf = [0u8; 128];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(b"HTTP/1.1 401 Unauthorized\r\nContent-Length: 0\r\n\r\n");
        }
    });
    assert!(probe(addr));
    server.join().unwrap();
    assert!(!probe(addr));
}
