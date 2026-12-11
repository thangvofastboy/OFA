//! Self-healing watchdog for the remote HTTP listener. Keeps failure counting,
//! exponential backoff, and restart caps pure and deterministic so tests can
//! drive the state machine with synthetic instants without sleeping.

use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::{Duration, Instant},
};

/// How often the watchdog probes the remote listener.
pub(super) const POLL_INTERVAL: Duration = Duration::from_secs(15);
/// Startup warm-up after a start or restart before misses count.
pub(super) const GRACE_PERIOD: Duration = Duration::from_secs(5);
/// Consecutive unhealthy probes required before triggering a restart.
pub(super) const FAIL_THRESHOLD: u32 = 3;
/// Initial restart backoff, doubled on each restart up to [`MAX_BACKOFF`].
pub(super) const BASE_BACKOFF: Duration = Duration::from_secs(5);
pub(super) const MAX_BACKOFF: Duration = Duration::from_secs(60);
/// Maximum consecutive restarts before giving up and surfacing an error.
pub(super) const MAX_RESTARTS: u32 = 5;

const PROBE_TIMEOUT: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Action {
    Keep,
    Restart { attempt: u32 },
    GiveUp,
}

#[derive(Debug)]
pub(super) struct Watchdog {
    started_at: Instant,
    misses: u32,
    restarts: u32,
    last_restart: Option<Instant>,
}

impl Watchdog {
    pub(super) fn new(started_at: Instant) -> Self {
        Self {
            started_at,
            misses: 0,
            restarts: 0,
            last_restart: None,
        }
    }

    pub(super) fn backoff_for(restart_count: u32) -> Duration {
        if restart_count == 0 {
            return Duration::ZERO;
        }
        let shift = restart_count.saturating_sub(1).min(4);
        BASE_BACKOFF.saturating_mul(1 << shift).min(MAX_BACKOFF)
    }

    pub(super) fn observe(&mut self, healthy: bool, paused: bool, now: Instant) -> Action {
        if paused {
            self.misses = 0;
            return Action::Keep;
        }
        if healthy {
            self.misses = 0;
            self.restarts = 0;
            self.last_restart = None;
            return Action::Keep;
        }
        if now.saturating_duration_since(self.started_at) < GRACE_PERIOD {
            self.misses = 0;
            return Action::Keep;
        }
        self.misses = self.misses.saturating_add(1);
        if self.misses < FAIL_THRESHOLD {
            return Action::Keep;
        }
        if self.restarts >= MAX_RESTARTS {
            self.misses = 0;
            return Action::GiveUp;
        }
        if let Some(last) = self.last_restart {
            let required = Self::backoff_for(self.restarts);
            if now.saturating_duration_since(last) < required {
                return Action::Keep;
            }
        }
        self.restarts += 1;
        self.last_restart = Some(now);
        self.started_at = now;
        self.misses = 0;
        Action::Restart {
            attempt: self.restarts,
        }
    }
}

/// Performs a lightweight loopback/LAN HTTP probe against `/api/health`.
/// Expects an HTTP status line back (`401` without auth or `200` on open routes);
/// refusing or timing out counts as unhealthy. Blocking: call off the UI thread.
pub(super) fn probe(address: SocketAddr) -> bool {
    let Ok(mut stream) = TcpStream::connect_timeout(&address, PROBE_TIMEOUT) else {
        return false;
    };
    let _ = stream.set_read_timeout(Some(PROBE_TIMEOUT));
    let _ = stream.set_write_timeout(Some(PROBE_TIMEOUT));
    let host = match address {
        SocketAddr::V4(_) => address.to_string(),
        SocketAddr::V6(v6) => format!("[{}]:{}", v6.ip(), v6.port()),
    };
    let req = format!("GET /api/health HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    if stream.write_all(req.as_bytes()).is_err() {
        return false;
    }
    let mut buf = [0u8; 32];
    match stream.read(&mut buf) {
        Ok(n) if n >= 5 => buf[..n].starts_with(b"HTTP/"),
        _ => false,
    }
}
