//! Read-only views of the updater for a run the user sent to the background:
//! whether it is still going, whether it has come to rest, and what to tell
//! the user once it has. Nothing here changes the worker or its states.
use super::{State, Updater, auto};

/// What a backgrounded run ended with, for the toast that says so.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum UpdateNotice {
    Available(String),
    Failed(String),
    Homebrew,
    Ready,
    Restart,
    UpToDate,
}

/// Whether the worker is busy with `state`.
pub(super) fn running(state: &State) -> bool {
    match state {
        State::Checking
        | State::Downloading { .. }
        | State::Installing
        | State::Upgrading { .. }
        | State::Cancelling
        | State::Restarting => true,
        State::Disabled(_)
        | State::Idle
        | State::Current
        | State::Available { .. }
        | State::Ready { .. }
        | State::Homebrew { .. }
        | State::Restart { .. }
        | State::Error(_) => false,
    }
}

/// Whether `state` is where the run comes to rest: the worker is idle and
/// automatic updating will not press a next button. `auto::step` ignores
/// `[updates] auto`, so `auto` is checked here.
pub(super) fn settled(state: &State, auto: bool, launch: bool) -> bool {
    !(running(state) || auto && auto::step(state, launch).is_some())
}

/// The notice for a backgrounded run that has just come to rest in `state`
/// after `previous`. A run the user did not send away, one still going, and
/// one that was already at rest say nothing. `pressed` is whether automatic
/// updating already pressed its button in `state`: a press that did not take
/// leaves nothing more to come.
pub(crate) fn update_notice(
    previous: &State,
    state: &State,
    auto: bool,
    launch: bool,
    pressed: bool,
    background: bool,
) -> Option<UpdateNotice> {
    if !background || settled(previous, auto, launch) || !settled(state, auto && !pressed, launch) {
        return None;
    }
    match state {
        State::Available { version, .. } => Some(UpdateNotice::Available(version.clone())),
        State::Ready { .. } => Some(UpdateNotice::Ready),
        State::Homebrew { .. } => Some(UpdateNotice::Homebrew),
        State::Restart { .. } => Some(UpdateNotice::Restart),
        State::Current => Some(UpdateNotice::UpToDate),
        // A check ends in Idle only when it found nothing to report; Idle
        // after a cancellation is not a result.
        State::Idle => matches!(previous, State::Checking).then_some(UpdateNotice::UpToDate),
        State::Error(reason) => Some(UpdateNotice::Failed(reason.clone())),
        State::Disabled(_)
        | State::Checking
        | State::Downloading { .. }
        | State::Installing
        | State::Upgrading { .. }
        | State::Cancelling
        | State::Restarting => None,
    }
}

impl Updater {
    /// Whether automatic updating already pressed its button in this state,
    /// so it will not press again.
    fn pressed(&self) -> bool {
        self.auto_pressed.as_ref() == Some(&self.state)
    }

    /// Whether the current run has come to rest; see `settled`.
    pub(crate) fn settled(&self) -> bool {
        settled(&self.state, self.auto && !self.pressed(), self.launching())
    }

    /// The notice for the move from `previous` to the current state; see
    /// `update_notice`.
    pub(crate) fn notice(&self, previous: &State, background: bool) -> Option<UpdateNotice> {
        update_notice(
            previous,
            &self.state,
            self.auto,
            self.launching(),
            self.pressed(),
            background,
        )
    }

    /// Puts the updater in `state` without a worker, for tests of what shows it.
    #[cfg(test)]
    pub(crate) fn set_state(&mut self, state: State) {
        self.state = state;
    }

    /// Marks automatic updating as having pressed its button in the current
    /// state, as `advance_auto` does, for tests.
    #[cfg(test)]
    pub(crate) fn set_auto_pressed(&mut self) {
        self.auto_pressed = Some(self.state.clone());
    }
}

#[cfg(test)]
mod tests;
