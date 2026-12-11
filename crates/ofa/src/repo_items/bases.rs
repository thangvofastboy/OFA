// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/repo_items/bases.rs.
// Changes: one local Git call, newest first and capped, no remote host or detached-HEAD lookup.

//! The commits a new checkout can start from: every local branch's tip with
//! its full commit hash, and which branch the main checkout's `HEAD` names, so
//! the new worktree dialog creates from exactly the commit it shows. Read from
//! the repository's own refs with one bounded Git call off the UI thread;
//! nothing is fetched.

use super::model::branch_name;
use crate::{
    Error,
    pull_request::{Input, clean, repository_key, run},
};
use std::{
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(10);
/// Rows kept for the picker. Refs are sorted newest first, so the cap drops
/// only the branches least likely to be wanted.
const LIMIT: usize = 500;
/// Whether the branch is the one `HEAD` names, its ref, and its commit.
const FORMAT: &str = "--format=%(HEAD)%00%(refname)%00%(objectname)";
/// The digits a shortened hash shows, as GitHub shows them.
const SHORT: usize = 7;

/// A commit's full object name: 40 hexadecimal digits for SHA-1, 64 for
/// SHA-256. Only [`Commit::parse`] makes one, so a ref name or a shortened
/// hash can never be sent as a base by mistake.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Commit(String);

impl Commit {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let text = text.trim();
        (matches!(text.len(), 40 | 64)
            && text
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)))
        .then(|| Self(text.to_owned()))
    }

    pub(crate) fn as_str(&self) -> &str {
        &self.0
    }

    /// The hash as the dialog shows it, never as it is sent.
    pub(crate) fn short(&self) -> &str {
        self.0.get(..SHORT).unwrap_or(&self.0)
    }
}

/// A local branch and the commit it points at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tip {
    pub name: String,
    pub commit: Commit,
}

impl Tip {
    pub(crate) fn matches(&self, query: &str) -> bool {
        self.name.to_lowercase().contains(query) || self.commit.as_str().starts_with(query)
    }
}

/// What a new checkout of the repository can start from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Bases {
    /// The branch `HEAD` names and its commit; none while it is detached.
    pub head: Option<Tip>,
    /// Local branches, whether or not a checkout has them, newest first.
    pub branches: Vec<Tip>,
}

/// The bases of the workspace's repository.
pub(crate) fn list(input: &Input, cancelled: &impl Fn() -> bool) -> crate::Result<Bases> {
    let deadline = Instant::now() + TIMEOUT;
    let repo_key = repository_key(input, deadline, cancelled)?;
    if !Path::new(&repo_key).is_absolute() {
        return Err(Error::PrAbsolutePath);
    }
    let mut command = Command::new("git");
    command
        .args(["-c", "core.fsmonitor=false", "--git-dir", &repo_key])
        .args([
            "for-each-ref",
            "--sort=-committerdate",
            FORMAT,
            "refs/heads",
        ]);
    let (ok, output) = run(&mut command, deadline, cancelled)?;
    if !ok {
        return Err(Error::GitFailed {
            operation: "list branches",
            details: clean(output.trim()),
        });
    }
    Ok(parse(&output))
}

/// `for-each-ref` lines as bases, in listed order. A line that is not a
/// branch with a full commit is left out. `HEAD`'s branch is found even past
/// the cap.
pub(super) fn parse(output: &str) -> Bases {
    let mut bases = Bases::default();
    for line in output.lines() {
        let mut fields = line.split('\0');
        let (Some(head), Some(name), Some(commit)) = (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let (Some(name), Some(commit)) = (
            name.strip_prefix("refs/heads/").and_then(branch_name),
            Commit::parse(commit),
        ) else {
            continue;
        };
        let tip = Tip { name, commit };
        if head == "*" {
            bases.head = Some(tip.clone());
        }
        if bases.branches.len() < LIMIT {
            bases.branches.push(tip);
        }
    }
    bases
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;
