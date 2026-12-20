//! `[updates] auto`: the app opens on its newest release. The check made at
//! launch carries on by itself: what it finds is downloaded, installed and
//! restarted into, as the update panel's buttons would, before the user is
//! at work. That run lasts at most [`LAUNCH_RUN`]: a download still going
//! then (a slow link) finishes like a later one. Later hourly checks only
//! download, so an update never restarts the app mid-session; it waits,
//! ready, for the next launch or a click.
use super::{State, Updater};
use std::time::{Duration, Instant};

/// How long after launch the launch check may still install and restart.
pub(super) const LAUNCH_RUN: Duration = Duration::from_secs(60);

/// The update panel's next button for `state`, when automatic updating
/// should press it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Download,
    Install,
    Upgrade,
    Restart,
}

/// What to do in `state`; `launch` while the check made at launch is still
/// carrying on.
pub(super) fn step(state: &State, launch: bool) -> Option<Step> {
    match state {
        State::Available { .. } => Some(Step::Download),
        State::Ready { .. } if launch => Some(Step::Install),
        State::Homebrew { .. } if launch => Some(Step::Upgrade),
        State::Restart { .. } if launch => Some(Step::Restart),
        _ => None,
    }
}

/// Whether `state` ends the launch's run: nothing newer, or a failure the
/// panel shows. An offer, a download or an install in flight carries on.
pub(super) fn ends_launch(state: &State) -> bool {
    matches!(
        state,
        State::Current | State::Error(_) | State::Disabled(_) | State::Idle
    )
}

impl Updater {
    /// Follows `[updates] auto`.
    pub(crate) fn set_auto(&mut self, auto: bool) {
        self.auto = auto;
    }

    /// Whether the check made at launch is still carrying on.
    pub(super) fn launching(&self) -> bool {
        self.launch.is_some()
    }

    /// Ends the launch run once [`LAUNCH_RUN`] has passed.
    pub(super) fn expire_launch(&mut self) {
        if self.launch.is_some_and(|until| Instant::now() >= until) {
            self.launch = None;
        }
    }

    /// Presses the next button for the current state, once per state.
    pub(super) fn advance_auto(&mut self) {
        if !self.auto {
            return;
        }
        if ends_launch(&self.state) && !matches!(self.state, State::Idle) {
            self.launch = None;
        }
        if self.auto_pressed.as_ref() == Some(&self.state) {
            return;
        }
        let Some(step) = step(&self.state, self.launching()) else {
            return;
        };
        self.auto_pressed = Some(self.state.clone());
        match step {
            Step::Download => self.download(),
            Step::Install => self.install(),
            Step::Upgrade => self.upgrade(),
            Step::Restart => self.restart(),
        }
    }
}

#[cfg(test)]
mod tests;
