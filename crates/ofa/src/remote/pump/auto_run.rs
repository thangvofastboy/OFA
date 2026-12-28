//! A phone's run now, once its run lock is taken and its job queued: what
//! the UI thread's answer, or its silence, leaves of the lock. A run that
//! started keeps the lock in a holder until it ends; one that was refused
//! lets it go. A job not answered in time may still run, so its lock waits
//! in the holder for the late answer, or for the job to be dropped unrun.
//! A junk run now settles the same way, with its own answer.
use super::{Answer, Answered, Failure};
use crate::housekeeping::{lock::RunLock, run::RunId, state::SkipReason};
use std::{sync::mpsc::RecvTimeoutError, time::Duration};

/// Whether a run began, as the holder learns it on its own thread.
pub(in crate::remote) type Started = Box<dyn FnOnce() -> bool + Send>;

/// Waits up to `within` for the answer on `sent`. `stamp` records the
/// attempt once a run is known to have started, on whichever thread learns
/// it; `hold` keeps `lock` until the run `Started` says began has ended.
pub(in crate::remote) fn settle(
    lock: RunLock,
    sent: Answered,
    within: Duration,
    stamp: impl FnOnce() + Send + 'static,
    hold: impl FnOnce(RunLock, Started),
) -> Result<Result<RunId, SkipReason>, Failure> {
    settle_with(lock, sent, within, stamp, hold, |answer| match answer {
        Answer::AutoStarted(started) => Some(started),
        _ => None,
    })
}

/// [`settle`] for a junk run now, which has no id until it claims.
pub(in crate::remote) fn settle_junk(
    lock: RunLock,
    sent: Answered,
    within: Duration,
    stamp: impl FnOnce() + Send + 'static,
    hold: impl FnOnce(RunLock, Started),
) -> Result<Result<(), SkipReason>, Failure> {
    settle_with(lock, sent, within, stamp, hold, |answer| match answer {
        Answer::JunkStarted(started) => Some(started),
        _ => None,
    })
}

/// [`settle`], with `started` reading whether an answer is a start.
fn settle_with<T: 'static>(
    lock: RunLock,
    sent: Answered,
    within: Duration,
    stamp: impl FnOnce() + Send + 'static,
    hold: impl FnOnce(RunLock, Started),
    started: fn(Answer) -> Option<Result<T, SkipReason>>,
) -> Result<Result<T, SkipReason>, Failure> {
    match sent.recv_timeout(within) {
        Ok(Ok(answer)) => {
            // Not a start: nothing runs, and the lock goes here.
            let started = started(answer).ok_or(Failure::Unavailable)?;
            if started.is_ok() {
                stamp();
                hold(lock, Box::new(|| true));
            }
            Ok(started)
        }
        Ok(Err(_)) | Err(RecvTimeoutError::Disconnected) => Err(Failure::Unavailable),
        Err(RecvTimeoutError::Timeout) => {
            hold(
                lock,
                Box::new(move || {
                    // Blocks until the UI thread answers or drops the job.
                    let began = matches!(
                        sent.recv().ok().and_then(Result::ok).and_then(started),
                        Some(Ok(_))
                    );
                    if began {
                        stamp();
                    }
                    began
                }),
            );
            Err(Failure::Unavailable)
        }
    }
}
