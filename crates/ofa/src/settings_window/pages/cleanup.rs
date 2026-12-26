//! Clean up: the automatic clean ups (after a scan, on a schedule, on SSH
//! devices), their limits, the last runs, and the Docker offers' thresholds.
//!
//! Turning an automatic clean up on asks first. The config key is written,
//! and the scope armed in `housekeeping.json`, only on the confirm, in that
//! order: a failed arm leaves a flag that does nothing ("not confirmed"),
//! never an armed scope a later hand edit could turn on. Turning one off
//! disarms it. The state is read and written off the UI thread; drawing uses
//! the copy kept here.
use super::super::SettingsWindow;
use crate::{
    config::{AUTO_EVERY_HOURS, AutoScopes, Cleanup},
    housekeeping::state::{self, Found, State},
    i18n::trk,
};
use gpui::*;
use std::{
    ops::RangeInclusive,
    sync::{Arc, Mutex},
};

mod view;

#[cfg(test)]
pub(in crate::settings_window) use view::HISTORY_SHOWN;

/// The schedule dropdown's choices; another interval shows as itself.
pub(in crate::settings_window) const SCHEDULES: [(&str, &str); 4] = [
    ("0", trk("Off")),
    ("24", trk("Daily")),
    ("72", trk("Every 3 days")),
    ("168", trk("Weekly")),
];

/// The hours the schedule dropdown's pick `index` sets.
pub(in crate::settings_window) fn schedule_hours(index: usize) -> Option<u64> {
    SCHEDULES.get(index)?.0.parse().ok()
}

/// The hours typed in the custom interval field: empty is off.
pub(in crate::settings_window) fn every_hours(text: &str) -> Option<u64> {
    if text.is_empty() {
        return Some(0);
    }
    text.parse()
        .ok()
        .filter(|hours| AUTO_EVERY_HOURS.contains(hours))
}

/// `text` as a whole number within `bounds`, as a config value.
pub(in crate::settings_window) fn whole(
    text: &str,
    bounds: RangeInclusive<u64>,
) -> Option<toml_edit::Value> {
    let value = text
        .parse::<u64>()
        .ok()
        .filter(|value| bounds.contains(value))?;
    i64::try_from(value).ok().map(toml_edit::Value::from)
}

/// An edit of a key that can turn an automatic clean up on or off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::settings_window) enum Change {
    // keep-sorted start
    AfterScan(bool),
    /// Hours between scheduled clean ups; 0 is off.
    EveryHours(u64),
    Ssh(bool),
    // keep-sorted end
}

impl Change {
    pub(in crate::settings_window) fn key(self) -> &'static str {
        match self {
            Self::AfterScan(_) => "cleanup.auto_after_scan",
            Self::EveryHours(_) => "cleanup.auto_every_hours",
            Self::Ssh(_) => "cleanup.auto_ssh",
        }
    }

    /// The value written; `None` removes the key, so turning one off leaves
    /// a file an OFA without these keys still loads.
    pub(in crate::settings_window) fn value(self) -> Option<toml_edit::Value> {
        match self {
            Self::AfterScan(on) | Self::Ssh(on) => on.then(|| true.into()),
            Self::EveryHours(0) => None,
            // Out of range is refused when the edited file is checked.
            Self::EveryHours(hours) => Some(i64::try_from(hours).unwrap_or(i64::MAX).into()),
        }
    }

    pub(in crate::settings_window) fn apply(self, cleanup: &mut Cleanup) {
        match self {
            Self::AfterScan(on) => cleanup.auto_after_scan = on,
            Self::EveryHours(hours) => cleanup.auto_every_hours = hours,
            Self::Ssh(on) => cleanup.auto_ssh = on,
        }
    }
}

/// A change the confirm panel asks about, or one saved at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::settings_window) struct Pending {
    /// What the config asks for after the change.
    after: AutoScopes,
    before: AutoScopes,
    /// `None` confirms what the config already asks for.
    pub(in crate::settings_window) change: Option<Change>,
    /// The scopes the panel lists, which its confirm arms.
    pub(in crate::settings_window) confirm: AutoScopes,
}

/// Why the page says the automatic clean ups are not as asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Problem {
    // keep-sorted start
    /// The config key could not be written.
    KeyNotSaved,
    /// A turn-off could not disarm, so its key was left as it was.
    NotDisarmed,
    /// The config was saved but the confirm was not: nothing runs yet.
    NotRecorded,
    OtherVersion,
    // keep-sorted end
}

/// The page's state between frames.
#[derive(Default)]
pub(in crate::settings_window) struct CleanupPage {
    #[cfg(test)]
    pub(in crate::settings_window) io: Option<CleanupIo>,
    pub(in crate::settings_window) pending: Option<Pending>,
    problem: Option<Problem>,
    /// The state as last read or written; `None` until the first read is
    /// back, which is not the same as "not confirmed".
    pub(in crate::settings_window) read: Option<state::Read>,
    /// Bumped by each read and write, so a read that returns after a newer
    /// one, or after a write, is dropped.
    revision: u64,
    /// Every recorded run shows, not only the last few.
    show_all: bool,
}

/// Stands in for the config file's `[cleanup]` and `housekeeping.json`, so
/// no test reaches the real ones.
#[cfg(test)]
#[derive(Clone)]
pub(in crate::settings_window) struct CleanupIo {
    pub(in crate::settings_window) cleanup: Arc<Mutex<Cleanup>>,
    pub(in crate::settings_window) state: std::path::PathBuf,
}

/// Where the page reads and writes.
#[cfg(not(test))]
#[derive(Clone)]
struct Files;

#[cfg(test)]
#[derive(Clone)]
struct Files(CleanupIo);

#[cfg(not(test))]
impl Files {
    fn read(&self) -> crate::Result<state::Read> {
        state::read()
    }

    fn write_key(&self, change: Change) -> crate::Result<()> {
        match change.value() {
            Some(value) => crate::config::Config::set_key(change.key(), value),
            None => crate::config::Config::unset_key(change.key()).map(drop),
        }
    }

    fn update<T>(&self, change: impl FnOnce(&mut State) -> T) -> crate::Result<T> {
        state::update(change)
    }
}

#[cfg(test)]
impl Files {
    fn read(&self) -> crate::Result<state::Read> {
        Ok(state::read_at(&self.0.state))
    }

    fn write_key(&self, change: Change) -> crate::Result<()> {
        if let Ok(mut cleanup) = self.0.cleanup.lock() {
            change.apply(&mut cleanup);
        }
        Ok(())
    }

    fn update<T>(&self, change: impl FnOnce(&mut State) -> T) -> crate::Result<T> {
        state::update_at(&self.0.state, change)
    }
}

/// What a write left for the page: the state it wrote, or why it could not.
type Written = Arc<Mutex<Option<Outcome>>>;

/// How a write ended, for the page.
enum Outcome {
    Failed(Problem),
    /// Written; the state as it left it, when it touched the state.
    Saved(Option<State>),
}

impl CleanupPage {
    /// Leaving the page drops its open confirm and what the last write met.
    pub(in crate::settings_window) fn leave(&mut self) {
        self.pending = None;
        self.problem = None;
    }
}

impl SettingsWindow {
    #[cfg(not(test))]
    fn cleanup_files(&self) -> Option<Files> {
        Some(Files)
    }

    #[cfg(test)]
    fn cleanup_files(&self) -> Option<Files> {
        self.cleanup.io.clone().map(Files)
    }

    #[cfg(not(test))]
    fn cleanup_loader(
        &self,
        cx: &App,
    ) -> impl FnOnce() -> crate::Result<super::super::Loaded> + Send + 'static + use<> {
        self.loader(cx)
    }

    #[cfg(test)]
    fn cleanup_loader(
        &self,
        _cx: &App,
    ) -> impl FnOnce() -> crate::Result<super::super::Loaded> + Send + 'static + use<> {
        let io = self.cleanup.io.clone();
        move || {
            let mut loaded = crate::settings_window::tests::skill_load()?;
            if let Some(cleanup) = io.and_then(|io| io.cleanup.lock().ok().map(|c| c.clone())) {
                loaded.config.cleanup = cleanup;
            }
            Ok(loaded)
        }
    }

    /// Reads the state off the UI thread for the page to draw.
    pub(in crate::settings_window) fn open_cleanup_page(&mut self, cx: &mut Context<Self>) {
        let Some(files) = self.cleanup_files() else {
            return;
        };
        self.cleanup.revision += 1;
        let revision = self.cleanup.revision;
        let read = cx.background_executor().spawn(async move { files.read() });
        cx.spawn(async move |this, cx| {
            // No state directory reads like a file that could not be read.
            let read = read.await.unwrap_or_else(|_| state::Read {
                found: Found::Unreadable,
                state: State::default(),
            });
            let _ = this.update(cx, |this, cx| {
                if this.cleanup.revision == revision {
                    this.cleanup.read = Some(read);
                    // The file as read now says whether it is another
                    // version's; a failed write stays shown until the page
                    // is left or a write succeeds.
                    if this.cleanup.problem == Some(Problem::OtherVersion) {
                        this.cleanup.problem = None;
                    }
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Why nothing may be turned on now: a state file this OFA must not
    /// write over, or one it could not read.
    fn cleanup_blocked(&self) -> Option<&'static str> {
        let found = self.cleanup.read.as_ref().map(|read| read.found);
        match found {
            Some(Found::OtherVersion) => Some(crate::i18n::tr(
                "The automatic clean up state was written by another OFA version",
            )),
            Some(Found::Unreadable) => Some(crate::i18n::tr(
                "The automatic clean up state could not be read",
            )),
            _ if self.cleanup.problem == Some(Problem::OtherVersion) => Some(crate::i18n::tr(
                "The automatic clean up state was written by another OFA version",
            )),
            _ => None,
        }
    }

    /// The scopes the config asks for that nothing armed; none until the
    /// state is read.
    fn cleanup_unarmed(&self) -> AutoScopes {
        self.cleanup
            .read
            .as_ref()
            .map_or_else(AutoScopes::default, |read| {
                read.state.not_confirmed(self.config.cleanup.auto_scopes())
            })
    }

    /// Applies `change`: after the confirm panel when it turns a scope on,
    /// otherwise at once. The panel lists what turns on and what else stays
    /// on unarmed. A change that turns nothing on, such as a turn-off or
    /// another interval, never asks, so a turn-off is never held back by the
    /// panel or by a state file this OFA cannot write.
    pub(in crate::settings_window) fn change_cleanup(
        &mut self,
        change: Change,
        cx: &mut Context<Self>,
    ) {
        let before = self.config.cleanup.auto_scopes();
        let mut cleanup = self.config.cleanup.clone();
        change.apply(&mut cleanup);
        let after = cleanup.auto_scopes();
        let turns_on = after.turns_on_from(before);
        if turns_on && self.cleanup_blocked().is_some() {
            self.sync_text_fields(cx);
            cx.notify();
            return;
        }
        // Not read yet counts as nothing armed, so it asks about all of it.
        let unread = State::default();
        let state = self
            .cleanup
            .read
            .as_ref()
            .map_or(&unread, |read| &read.state);
        let confirm = if turns_on {
            state.to_confirm(before, after)
        } else {
            AutoScopes::default()
        };
        let pending = Pending {
            after,
            before,
            change: Some(change),
            confirm,
        };
        if confirm.any() {
            self.cleanup.pending = Some(pending);
            cx.notify();
            return;
        }
        self.cleanup.pending = None;
        self.write_cleanup(pending, cx);
    }

    /// Asks to confirm the scopes the config turns on but nothing armed.
    fn confirm_unarmed(&mut self, cx: &mut Context<Self>) {
        let scopes = self.config.cleanup.auto_scopes();
        let confirm = self.cleanup_unarmed();
        if !confirm.any() || self.cleanup_blocked().is_some() {
            return;
        }
        self.cleanup.pending = Some(Pending {
            after: scopes,
            before: scopes,
            change: None,
            confirm,
        });
        cx.notify();
    }

    /// Saves the change the panel asked about. While another save runs it
    /// stays asked, for the next click.
    pub(in crate::settings_window) fn confirm_cleanup(&mut self, cx: &mut Context<Self>) {
        let Some(pending) = self.cleanup.pending else {
            return;
        };
        if self.busy() || self.quitting {
            return;
        }
        self.cleanup.pending = None;
        self.write_cleanup(pending, cx);
    }

    pub(in crate::settings_window) fn cancel_cleanup(&mut self, cx: &mut Context<Self>) {
        self.cleanup.pending = None;
        // A typed interval the panel asked about goes back to the saved one.
        self.sync_text_fields(cx);
        cx.notify();
    }

    /// Writes the config key, then arms what the panel listed and disarms
    /// what the change turned off, off the UI thread.
    fn write_cleanup(&mut self, pending: Pending, cx: &mut Context<Self>) {
        let Some(files) = self.cleanup_files() else {
            return;
        };
        let Pending {
            after,
            before,
            change,
            confirm,
        } = pending;
        let disarm = before.newly_on(after).any();
        let written: Written = Arc::default();
        let slot = written.clone();
        let operation = move || -> crate::Result<()> {
            let (outcome, result) = write_cleanup_files(&files, after, change, confirm, disarm);
            if let Ok(mut slot) = slot.lock() {
                *slot = Some(outcome);
            }
            result
        };
        let load = self.cleanup_loader(cx);
        self.save_with_completion(
            operation,
            load,
            false,
            move |this, _, cx| this.finish_cleanup_write(&written, cx),
            cx,
        );
    }

    fn finish_cleanup_write(&mut self, written: &Written, cx: &mut Context<Self>) {
        let Some(outcome) = written.lock().ok().and_then(|mut slot| slot.take()) else {
            return;
        };
        self.cleanup.revision += 1;
        self.cleanup.problem = match outcome {
            Outcome::Saved(state) => {
                if let Some(state) = state {
                    self.cleanup.read = Some(state::Read {
                        found: Found::Ok,
                        state,
                    });
                }
                None
            }
            Outcome::Failed(problem) => Some(problem),
        };
        cx.notify();
    }
}

/// Writes one clean up change. A turn-off disarms before its key goes, so a
/// failed disarm changes nothing; a turn-on writes its key before it arms,
/// so a failed arm leaves a flag that does nothing. The result is an error
/// only when the config was left as it was.
fn write_cleanup_files(
    files: &Files,
    after: AutoScopes,
    change: Option<Change>,
    confirm: AutoScopes,
    disarm: bool,
) -> (Outcome, crate::Result<()>) {
    let mut written = None;
    if disarm && !confirm.any() {
        match files.update(|state| {
            state.follow_config(after);
            state.clone()
        }) {
            Ok(state) => written = Some(state),
            // Another version's file arms nothing here: this OFA reads it
            // as no consent, and never writes over it.
            Err(crate::Error::Housekeeping(crate::housekeeping::Error::OtherVersion)) => {}
            Err(error) => return (Outcome::Failed(Problem::NotDisarmed), Err(error)),
        }
    }
    if let Some(change) = change
        && let Err(error) = files.write_key(change)
    {
        return (Outcome::Failed(Problem::KeyNotSaved), Err(error));
    }
    if !confirm.any() {
        return (Outcome::Saved(written), Ok(()));
    }
    let now = chrono::Utc::now();
    let armed = files.update(|state| {
        state.follow_config(after);
        state.grant_settings(confirm, now);
        state.clone()
    });
    // The config is saved either way; the page says what the state did.
    let outcome = match armed {
        Ok(state) => Outcome::Saved(Some(state)),
        Err(crate::Error::Housekeeping(crate::housekeeping::Error::OtherVersion)) => {
            Outcome::Failed(Problem::OtherVersion)
        }
        Err(_) => Outcome::Failed(Problem::NotRecorded),
    };
    (outcome, Ok(()))
}
