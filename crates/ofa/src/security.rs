//! Dependabot security alerts for repositories OFA tracks, read from
//! GitHub's GraphQL API with bounded sanitization and background execution.

pub(crate) mod fetch;
pub(crate) mod model;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

use chrono::{DateTime, Utc};
use gpui::Global;
use model::Repo;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}")]
    Github(#[source] Box<crate::Error>),
    #[error("No GitHub account is signed in")]
    NoToken,
    #[error("GitHub returned an unexpected security alerts response")]
    Output,
    #[error("Failed to parse security alerts: {0}")]
    Parse(#[from] serde_json::Error),
}

impl Error {
    pub(crate) fn rate_limited(&self) -> bool {
        matches!(
            self,
            Self::Github(inner) if matches!(**inner, crate::Error::GitHubRateLimit { .. })
        )
    }
}

/// Snapshot of the most recent background security scan, shared so `ofa security`
/// can print the app's last read without launching a separate GitHub request.
#[derive(Clone, Debug, Default)]
pub(crate) struct Latest {
    pub(crate) repos: Vec<Repo>,
    pub(crate) updated_at: Option<DateTime<Utc>>,
}

impl Global for Latest {}
