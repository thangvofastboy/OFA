//! Runs a minutes-long job on a thread of its own, since the shared
//! background pool is small, and lets a view follow it: the job writes its
//! progress, the view checks it a few times a second only while the job runs,
//! and one [`Slot`] per kind of job keeps a second run from starting anywhere
//! in the app until the first one ends.
use gpui::{AsyncWindowContext, Context, Task, WeakEntity, Window};
use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

/// How often a watching view looks at a running job's progress.
const PROGRESS_CHECK: Duration = Duration::from_millis(150);

#[derive(Debug, thiserror::Error)]
pub(crate) enum Error {
    #[error("this job is already running")]
    AlreadyRunning,
    #[error("could not start the job's thread")]
    Spawn(#[source] std::io::Error),
    #[error("the job stopped unexpectedly")]
    Stopped,
}

/// Whether a job of one kind is running anywhere in the app. Each kind owns
/// its own static slot, so unrelated jobs never refuse each other.
pub(crate) struct Slot(AtomicBool);

impl Slot {
    pub(crate) const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    #[cfg(test)]
    pub(crate) fn is_taken(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }

    /// Takes the slot for work that spans more than one thread, such as a
    /// clean up's scan, removal and worktrees; None while it is taken. Never
    /// pass a claimed slot to [`start`]: it would refuse.
    pub(crate) fn claim(&'static self) -> Option<Claim> {
        (!self.0.swap(true, Ordering::AcqRel)).then(|| Claim(self))
    }
}

/// A claimed [`Slot`]; dropping it frees the slot.
pub(crate) struct Claim(&'static Slot);

impl Drop for Claim {
    fn drop(&mut self) {
        self.0.0.store(false, Ordering::Release);
    }
}

/// Owned by the job's thread from before it starts. Dropping it, however
/// the thread ends, frees the slot first and then publishes the outcome, so a
/// view never sees an outcome while the slot is still taken, and a thread
/// that ends without one (a panic, a failed spawn) publishes [`Error::Stopped`].
struct Held<T: 'static> {
    slot: &'static Slot,
    outcome: Option<T>,
    finished: Arc<Mutex<Option<Result<T, Error>>>>,
}

impl<T> Held<T> {
    fn finish(&mut self, outcome: T) {
        self.outcome = Some(outcome);
    }
}

impl<T> Drop for Held<T> {
    fn drop(&mut self) {
        self.slot.0.store(false, Ordering::Release);
        let outcome = self.outcome.take().ok_or(Error::Stopped);
        *self.finished.lock().unwrap_or_else(PoisonError::into_inner) = Some(outcome);
    }
}

/// What a running job sees: where to write its progress and whether it was
/// asked to stop.
pub(crate) struct Job<'a, P> {
    progress: &'a Mutex<P>,
    cancel: &'a AtomicBool,
}

impl<P> Job<'_, P> {
    pub(crate) fn progress(&self) -> &Mutex<P> {
        self.progress
    }

    /// Whether the job should stop; a job checks it between items.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "tests only; a job passes `cancel_flag` on")
    )]
    pub(crate) fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }

    /// The flag itself, for work that takes one, such as a scan.
    pub(crate) fn cancel_flag(&self) -> &AtomicBool {
        self.cancel
    }
}

/// A started job, for the view that follows it.
pub(crate) struct Run<T, P> {
    progress: Arc<Mutex<P>>,
    cancel: Arc<AtomicBool>,
    finished: Arc<Mutex<Option<Result<T, Error>>>>,
    #[cfg(test)]
    worker: std::thread::JoinHandle<()>,
}

/// Starts `job` on a thread named `name`, unless a job holding `slot` runs.
pub(crate) fn start<T, P>(
    slot: &'static Slot,
    name: &str,
    progress: P,
    job: impl FnOnce(&Job<'_, P>) -> T + Send + 'static,
) -> Result<Run<T, P>, Error>
where
    T: Send + 'static,
    P: Send + 'static,
{
    if slot.0.swap(true, Ordering::AcqRel) {
        return Err(Error::AlreadyRunning);
    }
    let finished: Arc<Mutex<Option<Result<T, Error>>>> = Arc::default();
    let mut held = Held {
        slot,
        outcome: None,
        finished: finished.clone(),
    };
    let progress = Arc::new(Mutex::new(progress));
    let cancel = Arc::new(AtomicBool::new(false));
    let (reporting, cancelling) = (progress.clone(), cancel.clone());
    // On a spawn failure the closure, and with it `held`, is dropped here,
    // freeing the slot.
    let worker = std::thread::Builder::new()
        .name(name.to_owned())
        .spawn(move || {
            let outcome = job(&Job {
                progress: &reporting,
                cancel: &cancelling,
            });
            held.finish(outcome);
        })
        .map_err(Error::Spawn)?;
    #[cfg(not(test))]
    drop(worker);
    Ok(Run {
        progress,
        cancel,
        finished,
        #[cfg(test)]
        worker,
    })
}

impl<T, P> Run<T, P> {
    /// The progress the job writes, for the view to show.
    pub(crate) fn progress(&self) -> Arc<Mutex<P>> {
        self.progress.clone()
    }

    /// Asks the job to stop at its next check.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "tests only; a view cancels through its handle")
    )]
    pub(crate) fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    /// A handle that stops the job after `watch` has taken the run.
    pub(crate) fn canceller(&self) -> Arc<AtomicBool> {
        self.cancel.clone()
    }

    /// The outcome once the job has ended, handed over exactly once;
    /// [`Error::Stopped`] when its thread ended without one (a panic).
    pub(crate) fn poll(&self) -> Option<Result<T, Error>> {
        self.finished
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

/// Follows `run` from a view: notifies it when the progress changes, then
/// hands the outcome to `done`. The checks stop once the job has ended, the
/// view is gone, or the task is dropped; none of these stops the job.
pub(crate) fn watch<V, T, P>(
    run: Run<T, P>,
    window: &mut Window,
    cx: &mut Context<V>,
    done: impl FnOnce(&mut V, Result<T, Error>, &mut Window, &mut Context<V>) + 'static,
) -> Task<()>
where
    V: 'static,
    T: Send + 'static,
    P: Clone + PartialEq + Send + 'static,
{
    let timer = cx.background_executor().clone();
    cx.spawn_in(
        window,
        async move |this: WeakEntity<V>, cx: &mut AsyncWindowContext| {
            let mut shown = run
                .progress
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone();
            let outcome = loop {
                timer.timer(PROGRESS_CHECK).await;
                if this.upgrade().is_none() {
                    return;
                }
                if let Some(outcome) = run.poll() {
                    break outcome;
                }
                let now = run
                    .progress
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .clone();
                if now != shown {
                    shown = now;
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
            };
            let _ = this.update_in(cx, |this, window, cx| done(this, outcome, window, cx));
        },
    )
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
