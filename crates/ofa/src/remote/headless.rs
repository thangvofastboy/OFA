//! Whether this computer's user has logged in, for an OFA started headless
//! before login (`ofa --headless`). It is read from logind's runtime files
//! on a thread of its own, every [`POLL`]; nothing a client sends, not even
//! `app show`, changes it. A normal launch has no [`Login`] and never waits.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use std::time::Duration;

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
    history: super::prelogin_history::History,
    waiting: Arc<AtomicBool>,
}

impl gpui::Global for Login {}

impl Login {
    fn waiting() -> Self {
        Self {
            history: super::prelogin_history::History::default(),
            waiting: Arc::new(AtomicBool::new(true)),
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

    pub(in crate::remote) fn set(&self, state: LoginState) {
        self.waiting
            .store(state == LoginState::WaitingForLogin, Ordering::Release);
    }

    #[cfg(test)]
    pub(crate) fn fixed(state: LoginState) -> Self {
        let login = Self::waiting();
        login.set(state);
        login
    }

    /// Watches logind for this process's user on a thread of its own. When
    /// the thread cannot start, it keeps waiting: fail closed.
    pub(crate) fn watch() -> Self {
        let login = Self::waiting();
        let watched = login.clone();
        let uid = rustix::process::getuid().as_raw();
        let started = std::thread::Builder::new()
            .name("ofa-login".to_owned())
            .spawn(move || {
                let run = std::path::Path::new("/run/systemd");
                loop {
                    watched.set(read(run, uid));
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
