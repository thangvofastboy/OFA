//! `security`: the Dependabot alerts the orchestrator's Security tab last
//! read, kept app-wide. The app starts no read for a request; before the
//! first read the answer carries no time and no repository. Alert text came
//! from GitHub and was cleaned and bounded when read.
use crate::security::{Alert, Severity};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum SecurityOp {
    /// The alerts of every repository read, or of `repo` (`owner/name`),
    /// at least as severe as `min_severity`.
    List {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        repo: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        min_severity: Option<Severity>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum Reply {
    List {
        /// When the last read finished; `None` before the first.
        read_at: Option<DateTime<Utc>>,
        repositories: Vec<Repository>,
        /// Some alerts were left out to keep the answer bounded; each
        /// repository's `total` still counts them.
        cut: bool,
    },
}

/// What reading one repository's alerts gave.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum State {
    Open,
    /// Dependabot alerts are turned off for the repository.
    Off,
    /// The signed-in account may not read them.
    Hidden,
    /// The read failed; `error` says why.
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Repository {
    /// `owner/name` on github.com.
    pub(crate) name: String,
    /// Its Dependabot alerts page.
    pub(crate) url: String,
    pub(crate) state: State,
    /// The open alerts GitHub counts, of every severity.
    pub(crate) total: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) error: Option<String>,
    /// Most severe first.
    pub(crate) alerts: Vec<Alert>,
}

#[cfg(test)]
mod tests;
