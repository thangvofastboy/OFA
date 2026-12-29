//! Whether this computer's user has logged in, for an OFA started headless
//! before login (`ofa --headless`). It is read from logind's runtime files
//! on a thread of its own, every [`POLL`]; nothing a client sends, not even
//! `app show`, changes it. A normal launch has no [`Login`] and never waits.
use std::sync::{
    Arc,
    atomic::{AtomicBool, AtomicU64, Ordering},
};
use std::time::Duration;

/// Where logind keeps its runtime files.
const RUN: &str = "/run/systemd";

/// How often logind is read again.
pub(crate) const POLL: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoginState {
    LoggedIn,
    /// No active graphical session of this user: remote routes not marked
    /// for before login wait.
    WaitingForLogin,
}

/// The login state a headless app's remote API reads, and what was done
/// remotely before login. It starts waiting, so the moment before the first
/// read fails closed.
#[derive(Clone, Debug)]
pub(crate) struct Login {
    /// Whether remote control answers before login: the start at boot
    /// confirm and its switch, read from `autostart.json`. Starts off.
    before_login: Arc<AtomicBool>,
    /// Bumped every time `waiting` flips, invalidating open confirm tickets.
    epoch: Arc<AtomicU64>,
    history: super::prelogin_history::History,
    /// Set while the app switches between headless and a display; remote
    /// calls then get a retryable answer.
    switching: Arc<AtomicBool>,
    waiting: Arc<AtomicBool>,
    /// This process's user, whose logind files are read.
    uid: u32,
}

impl gpui::Global for Login {}

impl Login {
    fn waiting() -> Self {
        Self {
            before_login: Arc::new(AtomicBool::new(false)),
            epoch: Arc::new(AtomicU64::new(0)),
            history: super::prelogin_history::History::default(),
            switching: Arc::new(AtomicBool::new(false)),
            waiting: Arc::new(AtomicBool::new(true)),
            uid: rustix::process::getuid().as_raw(),
        }
    }

    pub(crate) fn history(&self) -> &super::prelogin_history::History {
        &self.history
    }

    /// Keeps an `ofa remote pair-code` issue, never the code, while the
    /// computer waits for login; `reported` is the SSH client's address.
    pub(crate) fn record_code_issued(&self, reported: Option<std::net::IpAddr>) {
        if self.state() != LoginState::WaitingForLogin {
            return;
        }
        self.history.record(super::prelogin_history::Entry {
            action: super::prelogin_history::Action::PairCodeIssued { reported },
            at: chrono::Utc::now(),
            device: None,
            status: None,
        });
    }

    pub(crate) fn state(&self) -> LoginState {
        match self.waiting.load(Ordering::Acquire) {
            true => LoginState::WaitingForLogin,
            false => LoginState::LoggedIn,
        }
    }

    /// Whether remote control may answer while the computer waits for login.
    pub(crate) fn remote_before_login(&self) -> bool {
        self.before_login.load(Ordering::Acquire)
    }

    /// Applies a change made in Settings before the next poll reads it.
    pub(crate) fn set_remote_before_login(&self, allowed: bool) {
        self.before_login.store(allowed, Ordering::Release);
    }

    pub(crate) fn switching(&self) -> bool {
        self.switching.load(Ordering::Acquire)
    }

    pub(crate) fn set_switching(&self, switching: bool) {
        self.switching.store(switching, Ordering::Release);
    }

    /// Reads logind now rather than at the next poll. It reads files: call
    /// it off the UI thread.
    pub(crate) fn check_now(&self) -> LoginState {
        let state = read(std::path::Path::new(RUN), self.uid);
        self.set(state);
        state
    }

    pub(crate) fn epoch(&self) -> u64 {
        self.epoch.load(Ordering::Acquire)
    }

    pub(in crate::remote) fn set(&self, state: LoginState) {
        let next = state == LoginState::WaitingForLogin;
        if self.waiting.swap(next, Ordering::AcqRel) != next {
            self.epoch.fetch_add(1, Ordering::AcqRel);
        }
    }

    #[cfg(test)]
    pub(crate) fn fixed(state: LoginState) -> Self {
        let login = Self::waiting();
        login.set(state);
        login.set_remote_before_login(true);
        login
    }

    /// Watches logind for this process's user on a thread of its own. When
    /// the thread cannot start, it keeps waiting: fail closed.
    pub(crate) fn watch() -> Self {
        let login = Self::waiting();
        let watched = login.clone();
        let started = std::thread::Builder::new()
            .name("ofa-login".to_owned())
            .spawn(move || {
                let state_dir = crate::preferences::state_dir();
                loop {
                    if let Some(dir) = &state_dir {
                        watched.set_remote_before_login(
                            crate::autostart::saved(dir).remote_before_login(),
                        );
                    }
                    watched.check_now();
                    std::thread::sleep(POLL);
                }
            });
        if let Err(error) = started {
            tracing::error!(%error, "could not watch for login; remote control waits for it");
        }
        login
    }
}

/// The state logind's files under `run` (`/run/systemd`) say for `uid`. A
/// missing or unreadable file reads as waiting.
pub(crate) fn read(run: &std::path::Path, uid: u32) -> LoginState {
    let user = std::fs::read_to_string(run.join("users").join(uid.to_string())).ok();
    state_of(user.as_deref(), uid, |id| {
        std::fs::read_to_string(run.join("sessions").join(id)).ok()
    })
}

/// The state a user file and its sessions' files say: logged in only when
/// the user's display session is an active graphical session of `uid`.
pub(crate) fn state_of(
    user: Option<&str>,
    uid: u32,
    session: impl FnOnce(&str) -> Option<String>,
) -> LoginState {
    let logged_in = user
        .and_then(|user| field(user, "DISPLAY"))
        // A session id is letters and digits; anything else is not a file name.
        .filter(|id| !id.is_empty() && id.chars().all(|c| c.is_ascii_alphanumeric()))
        .and_then(session)
        .is_some_and(|text| {
            let uid = uid.to_string();
            field(&text, "UID") == Some(uid.as_str())
                && field(&text, "ACTIVE") == Some("1")
                // A session logging out is no longer one to show on.
                && field(&text, "STATE") != Some("closing")
                && matches!(field(&text, "TYPE"), Some("x11" | "wayland" | "mir"))
        });
    match logged_in {
        true => LoginState::LoggedIn,
        false => LoginState::WaitingForLogin,
    }
}

/// The value of `KEY=value` in an environment-style file.
fn field<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().find_map(|line| {
        line.strip_prefix(key)
            .and_then(|rest| rest.strip_prefix('='))
            .map(str::trim)
    })
}
