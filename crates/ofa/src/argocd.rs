//! Argo CD, read through the user's own `argocd` login: the applications it
//! lists, and a fixed set of actions on one of them. OFA keeps no Argo CD
//! credential; the CLI's session does. Reads run without a shell and are
//! bounded (`crate::process`). Details, diff and sync open in a terminal tab
//! as one fixed line, with the app name in the tab's environment (`launch`),
//! so the user sees the output of a sync. Every read blocks: call it from a
//! worker.

mod cli;
mod launch;
mod parse;
mod state;
mod tab;

pub(crate) use cli::{app_state, apps, current_server, rollback_app, sync_app};
pub(crate) use launch::{Action, Launch};
pub(crate) use parse::{App, Health, SyncState};
pub(crate) use state::{AppState, Deployed, Server};

#[cfg(test)]
mod tests;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("argocd's answer was not understood")]
    Answer(#[source] serde_json::Error),
    /// The CLI's own words, cleaned and bounded.
    #[error("{0}")]
    Argocd(String),
    #[error("argocd is not installed on this machine")]
    Missing,
    #[error("{0:?} is not an Argo CD application name")]
    Name(String),
    #[error(transparent)]
    Process(#[from] crate::process::Error),
    #[error("Argo CD opens on this machine; switch to it first")]
    Remote,
    #[error("the application list is too large to read here")]
    TooMany,
    // keep-sorted end
}

pub type Result<T> = std::result::Result<T, Error>;

/// Whether `name` may name an application in a launch line's environment.
/// Argo CD allows lowercase letters, digits, `-`, `.` and `_`; a name that
/// starts with `-` could be read as an option, so it is refused.
pub(crate) fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 253
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_'))
}
