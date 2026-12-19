//! `[linear]`: which Linear issues the right bar's Linear tab lists. Empty
//! lists filter nothing.
use serde::Deserialize;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct Linear {
    /// Emails of the people the issues are assigned to.
    pub assignees: Vec<String>,
    /// Workflow state names, such as "In Progress".
    pub statuses: Vec<String>,
    /// Team keys to list in the Linear tab, such as "ENG".
    pub teams: Vec<String>,
}

/// The most entries either list takes, and the longest one.
pub(crate) const MAX_ENTRIES: usize = 20;
pub(crate) const MAX_LEN: usize = 100;

/// Whether `email` looks like one: something, an `@`, something, no spaces.
pub(crate) fn valid_email(email: &str) -> bool {
    email.len() <= MAX_LEN
        && !email.chars().any(|c| c.is_whitespace() || c.is_control())
        && email
            .split_once('@')
            .is_some_and(|(name, host)| !name.is_empty() && host.contains('.'))
}

/// Whether `status` is a plausible workflow state name.
pub(crate) fn valid_status(status: &str) -> bool {
    !status.is_empty() && status.len() <= MAX_LEN && !status.chars().any(char::is_control)
}

/// Whether `team` looks like a Linear team key (`ENG`, `OPS-1`).
pub(crate) fn valid_team_key(team: &str) -> bool {
    !team.is_empty()
        && team.len() <= 20
        && team
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}
