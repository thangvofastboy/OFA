//! At boot the address remote control binds may not exist yet: the service
//! starts before Tailscale or the LAN is up. Only that failure waits; the
//! app tries again, backing off to a cap, until the address comes, the
//! settings change, or remote control is turned off.

use super::{config::Settings, devices::Store, pump::Remote};
use gpui::{App, Global, Task};
use std::{io, sync::Arc, time::Duration};

pub(super) const FIRST_WAIT: Duration = Duration::from_secs(1);
pub(super) const MAX_WAIT: Duration = Duration::from_secs(30);

/// What one attempt asks of the wait.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Outcome {
    Done,
    Retry,
}

/// The wait pending, if any. Replacing it drops, and so cancels, the older.
struct Pending(#[allow(dead_code, reason = "kept only to own the task")] Task<()>);

impl Global for Pending {}

/// How long to wait before attempt `attempt` (from 1): [`FIRST_WAIT`],
/// doubling each time, never past [`MAX_WAIT`].
pub(super) fn delay(attempt: u32) -> Duration {
    let doublings = attempt.saturating_sub(1).min(16);
    FIRST_WAIT.saturating_mul(1 << doublings).min(MAX_WAIT)
}

/// The failure a wait is for: an address this computer lacks. Any other
/// error comes back unchanged.
pub(super) fn waiting(error: super::Error) -> Result<crate::startup::Error, super::Error> {
    match error {
        super::Error::Bind { addr, source } if source.kind() == io::ErrorKind::AddrNotAvailable => {
            Ok(crate::startup::Error::WaitingForAddress { addr, source })
        }
        other => Err(other),
    }
}

/// Calls `try_again` after each backoff step until it answers
/// [`Outcome::Done`]. A newer wait replaces the pending one.
pub(super) fn retry(cx: &mut App, mut try_again: impl FnMut(&mut App) -> Outcome + 'static) {
    let timer = cx.background_executor().clone();
    let task = cx.spawn(async move |cx| {
        let mut attempt = 0u32;
        loop {
            attempt = attempt.saturating_add(1);
            timer.timer(delay(attempt)).await;
            if cx.update(|cx| try_again(cx)) == Outcome::Done {
                return;
            }
        }
    });
    cx.set_global(Pending(task));
}

/// Records a failed start: an address still missing waits for it, with
/// [`resume`] for the same `generation`; any other error is only shown.
pub(super) fn failed(
    error: super::Error,
    settings: Settings,
    peer_confirmed: bool,
    store: Arc<Store>,
    generation: u64,
    cx: &mut App,
) -> String {
    match waiting(error) {
        Ok(wait) => {
            tracing::info!(error = %wait, "Remote control waits for its address");
            retry(cx, move |cx| {
                resume(&settings, peer_confirmed, &store, generation, cx)
            });
            wait.to_string()
        }
        Err(error) => {
            tracing::warn!(%error, "Remote control did not start");
            error.to_string()
        }
    }
}

/// One attempt of the wait: binds `settings` unless a newer change, a
/// turn-off or a listener already running made it moot.
pub(super) fn resume(
    settings: &Settings,
    peer_confirmed: bool,
    store: &Arc<Store>,
    generation: u64,
    cx: &mut App,
) -> Outcome {
    let current = cx.try_global::<Remote>().is_some_and(|remote| {
        remote.generation == generation && remote.settings.enabled && remote.running.is_none()
    });
    if !current {
        return Outcome::Done;
    }
    let started = super::pump::start(settings.clone(), peer_confirmed, store.clone(), cx);
    let (error, outcome) = match started {
        Ok(running) => {
            cx.global_mut::<Remote>().running = Some(running);
            (None, Outcome::Done)
        }
        Err(error) => match waiting(error) {
            Ok(wait) => (Some(wait.to_string()), Outcome::Retry),
            Err(error) => {
                tracing::warn!(%error, "Remote control did not start");
                (Some(error.to_string()), Outcome::Done)
            }
        },
    };
    if outcome == Outcome::Done && error.is_none() {
        tracing::info!("Remote control started once its address came up");
    }
    if cx.has_global::<Remote>() {
        cx.global_mut::<Remote>().error = error;
    }
    outcome
}
