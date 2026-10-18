//! Gate work on threads of its own: a tool run can take fifteen minutes,
//! longer than the background executor should be held. The view polls the
//! answer from its tick; dropping the handle cancels the work.
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver, TryRecvError},
    },
    thread,
};

/// Work running on its own thread.
#[derive(Debug)]
pub(crate) struct Background<T> {
    answer: Receiver<T>,
    cancelled: Arc<AtomicBool>,
}

/// What a poll found.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Polled<T> {
    Waiting,
    Done(T),
    /// The thread ended without answering.
    Lost,
}

impl<T: Send + 'static> Background<T> {
    /// Starts `work` on a thread named `name`; it gets the cancellation flag.
    pub(crate) fn start(
        name: &str,
        work: impl FnOnce(&AtomicBool) -> T + Send + 'static,
    ) -> std::io::Result<Self> {
        let (send, answer) = mpsc::sync_channel(1);
        let cancelled = Arc::new(AtomicBool::new(false));
        let flag = cancelled.clone();
        thread::Builder::new().name(name.into()).spawn(move || {
            let _ = send.send(work(&flag));
        })?;
        Ok(Self { answer, cancelled })
    }

    /// The answer, once there is one.
    pub(crate) fn poll(&self) -> Polled<T> {
        match self.answer.try_recv() {
            Ok(value) => Polled::Done(value),
            Err(TryRecvError::Empty) => Polled::Waiting,
            Err(TryRecvError::Disconnected) => Polled::Lost,
        }
    }
}

impl<T> Drop for Background<T> {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}
