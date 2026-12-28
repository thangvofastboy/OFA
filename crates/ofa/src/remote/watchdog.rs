// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86:
// crates/sheprd-gpui/src/remote/supervisor/heal.rs (commits 4e6c071b9, 874cbabe7).
// Changes: OFA's phone server runs in this process, so only the supervisor half applies; a probe
// of the listener's own address replaces the daemon status poll, and repeated failures stop
// after a bounded number of restarts instead of retrying forever.
//! Restarts a phone server that silently stopped answering. Every 15 seconds
//! it asks the listener's own address for its page; three misses in a row
//! (no answer from it or the peer listener, or a thread gone) restart it through `pump::restart`, then
//! again after a backoff of 5 seconds doubling to 60 until it answers. After
//! [`MAX_ATTEMPTS`] restarts it stops and leaves the error showing, so a port
//! taken by another program is not fought over. It never acts while remote
//! control is off, while saving its settings failed, or while the remote
//! control window is open for pairing. The probe runs off the UI thread.
use super::pump::{self, Remote};
use crate::{i18n::tr, window::Flash};
use gpui::App;
use std::{
    io::{Read, Write},
    net::{SocketAddr, TcpStream},
    time::Duration,
};

/// How often a healthy listener is asked.
pub(super) const INTERVAL: Duration = Duration::from_secs(15);
/// Misses in a row before the first restart.
pub(super) const MISSES: u32 = 3;
/// Restarts in a row before giving up until the settings change.
pub(super) const MAX_ATTEMPTS: u32 = 6;
/// First wait after a restart, doubling up to [`MAX_BACKOFF`].
const INITIAL_BACKOFF: Duration = Duration::from_secs(5);
const MAX_BACKOFF: Duration = Duration::from_secs(60);
/// How long the probe waits to connect, send, and read.
const PROBE_TIME: Duration = Duration::from_secs(5);

/// What one look at remote control found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Probe {
    /// The listener answered.
    Healthy,
    /// It did not answer, or its thread is gone.
    Missed,
    /// Remote control is off: nothing to watch.
    Off,
    /// It must not be touched now: pairing, or its settings failed to save.
    Paused,
}

/// What to do next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    /// Look again after this long.
    Wait(Duration),
    /// Restart now, attempt number `attempt`, and look again after `then`.
    Restart { attempt: u32, then: Duration },
    /// Stop restarting; say so once.
    GiveUp,
}

/// The counters between looks. Time is the caller's: each step says how
/// long to wait, so tests need no clock.
#[derive(Debug, Default)]
pub(super) struct Watchdog {
    attempts: u32,
    gave_up: bool,
    misses: u32,
}

impl Watchdog {
    pub(super) fn observe(&mut self, probe: Probe) -> Step {
        match probe {
            Probe::Healthy | Probe::Off => {
                *self = Self::default();
                Step::Wait(INTERVAL)
            }
            Probe::Paused => {
                self.misses = 0;
                Step::Wait(INTERVAL)
            }
            Probe::Missed if self.gave_up => Step::Wait(INTERVAL),
            Probe::Missed => {
                self.misses = self.misses.saturating_add(1);
                // Once restarting, each miss after its backoff restarts again.
                if self.attempts == 0 && self.misses < MISSES {
                    return Step::Wait(INTERVAL);
                }
                if self.attempts >= MAX_ATTEMPTS {
                    self.gave_up = true;
                    return Step::GiveUp;
                }
                self.misses = 0;
                self.attempts += 1;
                Step::Restart {
                    attempt: self.attempts,
                    then: backoff(self.attempts),
                }
            }
        }
    }
}

/// The wait after 1-based restart `attempt`.
pub(super) fn backoff(attempt: u32) -> Duration {
    let shift = attempt.saturating_sub(1).min(16);
    INITIAL_BACKOFF
        .saturating_mul(1_u32 << shift)
        .min(MAX_BACKOFF)
}

/// What the UI thread sees, before any network.
enum Look {
    Off,
    Paused,
    /// Enabled, but no listener thread serves.
    Gone,
    /// The phone listener's address, and the peer listener's when it serves.
    Serving(SocketAddr, Option<SocketAddr>),
}

fn look(cx: &App) -> (u64, Look) {
    let Some(remote) = cx.try_global::<Remote>() else {
        return (0, Look::Off);
    };
    let look = if !remote.settings.enabled {
        Look::Off
    } else if remote.apply_failed || super::panel::is_open(cx) {
        Look::Paused
    } else {
        match &remote.running {
            Some(running) if running.serving() => {
                Look::Serving(running.address, running.peer.serving())
            }
            _ => Look::Gone,
        }
    };
    (remote.generation, look)
}

/// Whether something answers HTTP at `address`. It asks for the page, which
/// needs no token, so the probe never counts toward the lockout. Blocks.
pub(super) fn answers(address: SocketAddr) -> bool {
    let Ok(mut stream) = TcpStream::connect_timeout(&address, PROBE_TIME) else {
        return false;
    };
    if stream.set_read_timeout(Some(PROBE_TIME)).is_err()
        || stream.set_write_timeout(Some(PROBE_TIME)).is_err()
    {
        return false;
    }
    let request = format!("GET / HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\n\r\n");
    if stream.write_all(request.as_bytes()).is_err() {
        return false;
    }
    let mut head = [0_u8; 9];
    stream.read_exact(&mut head).is_ok() && &head == b"HTTP/1.1 "
}

/// Starts watching. The normal app calls it once, after remote control is
/// installed.
pub(super) fn watch(cx: &mut App) {
    let timer = cx.background_executor().clone();
    cx.spawn(async move |cx| {
        let mut watchdog = Watchdog::default();
        let mut generation = None;
        let mut wait = INTERVAL;
        loop {
            timer.timer(wait).await;
            let (current, seen) = cx.update(|cx| look(cx));
            // A settings change is a fresh start, and ends a give-up.
            if generation.replace(current) != Some(current) {
                watchdog = Watchdog::default();
            }
            let probe = match seen {
                Look::Off => Probe::Off,
                Look::Paused => Probe::Paused,
                Look::Gone => Probe::Missed,
                Look::Serving(address, peer) => {
                    let both = async move { answers(address) && peer.is_none_or(answers) };
                    if timer.spawn(both).await {
                        Probe::Healthy
                    } else {
                        Probe::Missed
                    }
                }
            };
            wait = match watchdog.observe(probe) {
                Step::Wait(next) => next,
                Step::Restart { attempt, then } => {
                    tracing::warn!(attempt, "Remote control stopped answering; restarting it");
                    cx.update(|cx| heal(current, cx));
                    then
                }
                Step::GiveUp => {
                    tracing::warn!(
                        attempts = MAX_ATTEMPTS,
                        "Remote control did not come back; no more restarts until its settings change"
                    );
                    cx.update(give_up);
                    INTERVAL
                }
            };
        }
    })
    .detach();
}

/// Restarts the listener with the running settings, unless they changed
/// since the look.
fn heal(generation: u64, cx: &mut App) {
    let Some(remote) = cx.try_global::<Remote>() else {
        return;
    };
    if remote.generation != generation {
        return;
    }
    let (settings, confirmed) = (remote.settings.clone(), remote.peer_confirmed);
    pump::restart(
        settings.clone(),
        settings,
        generation,
        (Ok(true), confirmed),
        cx,
    );
    flash(
        Flash::warning(tr("Remote control stopped answering; OFA restarted it.")),
        cx,
    );
}

fn give_up(cx: &mut App) {
    if cx.has_global::<Remote>() && cx.global::<Remote>().error.is_none() {
        cx.global_mut::<Remote>().error = Some(
            tr("Remote control stopped answering and did not come back after several restarts.")
                .to_owned(),
        );
    }
    flash(
        Flash::warning(tr(
            "Remote control did not come back; open Remote control to see why.",
        )),
        cx,
    );
}

fn flash(flash: Flash, cx: &mut App) {
    let _ = super::desk::with_window(cx, |view, _, cx| {
        view.show_flash(flash, cx);
        Ok(())
    });
}
