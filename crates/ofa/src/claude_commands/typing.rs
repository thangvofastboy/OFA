//! One command typed into Claude's prompt at a time, from the phone or the
//! palette: each holds the lock from its words to its Enter, so another's
//! words never land between them.

use std::sync::{Arc, Condvar, Mutex, PoisonError};

/// Shared by the phone's routes and every window, as an app global.
#[derive(Clone, Debug, Default)]
pub(crate) struct TypingLock(Arc<Inner>);

#[derive(Debug, Default)]
struct Inner {
    busy: Mutex<bool>,
    free: Condvar,
}

impl gpui::Global for TypingLock {}

impl TypingLock {
    /// Waits until no one else is typing: never on the UI thread.
    pub(crate) fn hold(&self) -> Guard {
        let mut busy = self.0.busy.lock().unwrap_or_else(PoisonError::into_inner);
        while *busy {
            busy = self
                .0
                .free
                .wait(busy)
                .unwrap_or_else(PoisonError::into_inner);
        }
        *busy = true;
        Guard(self.0.clone())
    }

    /// The lock if no one is typing. It never waits for a holder, whose
    /// typing can take a while, so the UI thread may ask: the inner mutex is
    /// only ever held for the instant of a check.
    pub(crate) fn try_hold(&self) -> Option<Guard> {
        let mut busy = self.0.busy.lock().unwrap_or_else(PoisonError::into_inner);
        if *busy {
            return None;
        }
        *busy = true;
        Some(Guard(self.0.clone()))
    }
}

/// Typing is under way until this drops, on every exit path.
#[must_use]
#[derive(Debug)]
pub(crate) struct Guard(Arc<Inner>);

impl Drop for Guard {
    fn drop(&mut self) {
        *self.0.busy.lock().unwrap_or_else(PoisonError::into_inner) = false;
        self.0.free.notify_one();
    }
}
