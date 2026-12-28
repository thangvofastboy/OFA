//! The SSH devices a scheduled job goes on to once its run on this machine
//! ended (section 9 of the auto clean up plan). Each device runs in turn,
//! once per job by its SSH target, and the job keeps the run lock while one
//! runs; a device no window reaches, or whose window refuses, is recorded
//! skipped with why. A run of the job cancelled ends it: every device
//! left is recorded skipped as cancelled and none is contacted. A phone's
//! run now never comes here.
use super::{HostSkip, Outcome, run::RunId};

/// An SSH device the windows show, by its SSH target.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Device {
    /// Whether a window is connected to it now.
    pub(crate) connected: bool,
    pub(crate) target: String,
}

/// The devices one scheduled job has had its turn on.
#[derive(Debug, Default)]
pub(crate) struct Round {
    done: Vec<String>,
    /// The job's run that went last: on this machine, then on a device.
    last: Option<RunId>,
}

impl Round {
    /// The round of the job whose run on this machine is `run`.
    pub(crate) fn after(run: RunId) -> Self {
        Self {
            done: Vec::new(),
            last: Some(run),
        }
    }

    /// The job's run `run` started on a device.
    pub(crate) fn ran(&mut self, run: Option<RunId>) {
        self.last = run;
    }

    /// Whether the job's last run, as `ended` says how a run ended, was
    /// cancelled, which ends the job.
    pub(crate) fn cancelled(&self, ended: impl FnOnce(RunId) -> Option<Outcome>) -> bool {
        self.last.and_then(ended) == Some(Outcome::Cancelled)
    }

    /// Passes every device of `devices` that has not had its turn to
    /// `skip` for `reason`, contacting none.
    pub(crate) fn end(
        &mut self,
        devices: &[Device],
        reason: HostSkip,
        mut skip: impl FnMut(&str, HostSkip),
    ) {
        for device in devices {
            if self.done.contains(&device.target) {
                continue;
            }
            self.done.push(device.target.clone());
            skip(&device.target, reason);
        }
    }

    /// Goes on with the next of `devices` that has not had its turn: one no
    /// window is connected to is passed to `skip` and the next is tried; a
    /// connected one is handed to `start`, whose refusal goes to `skip`
    /// too. True when a device's run started, which then holds the lock.
    pub(crate) fn advance(
        &mut self,
        devices: &[Device],
        mut start: impl FnMut(&str) -> Result<(), HostSkip>,
        mut skip: impl FnMut(&str, HostSkip),
    ) -> bool {
        for device in devices {
            if self.done.contains(&device.target) {
                continue;
            }
            self.done.push(device.target.clone());
            if !device.connected {
                skip(&device.target, HostSkip::Disconnected);
                continue;
            }
            match start(&device.target) {
                Ok(()) => return true,
                Err(reason) => skip(&device.target, reason),
            }
        }
        false
    }
}
