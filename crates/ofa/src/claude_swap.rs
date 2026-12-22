//! The bridge to claude-swap (<https://github.com/thangvofastboy/claude-swap>),
//! which keeps several Claude accounts as profiles under
//! `~/.config/claude-cli-profiles` and runs a Claude Code under one of them
//! by pointing it at an isolated `CLAUDE_CONFIG_DIR`
//! (`.sessions/<name>`). OFA uses it so each agent can run under its own
//! profile, or the one with the most quota left.
//!
//! OFA only reads what claude-swap leaves for others: the profile names, the
//! disabled list, and the usage cache. It never opens a profile file, which
//! holds the account's credentials. Getting a session ready is claude-swap's
//! own work, done by running its `swap.js`.
//!
//! - `recent`: profiles lately given to an agent.
//! - `usage`: reading the cache and ranking profiles.
//! - `session`: the session directory and getting it ready.

mod recent;
mod session;
mod switch;
mod usage;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

pub(crate) use recent::{assigned, busy, released};
#[cfg(test)]
pub(crate) use session::SessionDir;
pub(crate) use session::session_dir;
pub(crate) use session::{find_swap_js, prepare};
pub(crate) use switch::{current, switch};
pub(crate) use usage::{Profile, least_used, profiles, sort_for_display};

use std::path::{Path, PathBuf};

/// The directory claude-swap keeps profiles in, under `home`.
pub(crate) fn profiles_dir(home: &Path) -> PathBuf {
    home.join(".config").join("claude-cli-profiles")
}

/// Why a profile could not be made ready.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("Profile {profile:?} is not a plain profile name")]
    BadName { profile: String },
    #[error("claude-swap has no profile {profile:?}")]
    NoProfile { profile: String },
    #[error("OFA cannot find claude-swap's `swap.js`; set CLAUDE_SWAP_JS to its path")]
    NotInstalled,
    #[error("claude-swap could not prepare profile {profile:?}: {detail}")]
    Prepare { profile: String, detail: String },
    #[error("Cannot run claude-swap's `swap.js` ({path})")]
    Run {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("claude-swap could not switch to profile {profile:?}: {detail}")]
    Switch { profile: String, detail: String },
    #[error("claude-swap's `swap.js` ({path}) did not finish in time")]
    TimedOut { path: PathBuf },
    // keep-sorted end
}

pub type Result<T> = std::result::Result<T, Error>;
