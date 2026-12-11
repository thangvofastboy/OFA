// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/security.rs.
// Changes: Dependabot alerts only, for the orchestrator's sources; no disk cache; the last read is
// kept app-wide for `ofa security`.
//! Dependabot security alerts: the open alerts of the github.com
//! repositories the orchestrator's sources name, most severe first. The
//! orchestrator's Security tab reads them on a worker (`fetch`) and keeps
//! its last read in [`Last`], which `ofa security` answers from. Alert text
//! is remote and untrusted: cleaned and bounded when parsed, never run, and
//! an agent's prompt is built only from validated fields.

mod fetch;
mod model;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

pub(crate) use fetch::{INTERVAL, read};
pub(crate) use model::{Alert, Alerts, Repo, Severity, valid_name};

use chrono::{DateTime, Utc};
use std::path::PathBuf;

/// Repositories [`Last`] keeps at most; the oldest read goes first.
const MAX_REPOS: usize = 32;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("Cannot read GitHub's alerts listing: {0}")]
    Json(#[from] serde_json::Error),
    #[error("GitHub's answer had no repository in it")]
    Output,
    #[error("{} is not a path OFA can read a remote from", path.display())]
    Path { path: PathBuf },
    // keep-sorted end
}

/// The last read of each repository, app-wide: every orchestrator view's
/// Security tab adds its own, and `ofa security` answers from it.
#[derive(Debug, Default)]
pub(crate) struct Last {
    #[cfg_attr(not(unix), allow(dead_code))] // only the unix control socket reads it
    pub(crate) repos: Vec<Repo>,
    /// When a read last finished; `None` before the first.
    #[cfg_attr(not(unix), allow(dead_code))]
    pub(crate) read_at: Option<DateTime<Utc>>,
}

impl gpui::Global for Last {}

impl Last {
    /// Takes a finished read: each repository in it replaces its older read,
    /// and the others' stay, as another window may have read them.
    pub(crate) fn keep(&mut self, read: &[Repo], now: DateTime<Utc>) {
        for repo in read {
            self.repos
                .retain(|kept| !kept.name.eq_ignore_ascii_case(&repo.name));
            self.repos.push(repo.clone());
        }
        let over = self.repos.len().saturating_sub(MAX_REPOS);
        self.repos.drain(..over);
        self.read_at = Some(now);
    }
}
