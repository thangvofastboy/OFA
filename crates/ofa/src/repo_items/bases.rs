//! Local branches available as starting points for a new worktree, each with
//! its full commit object ID so a worktree starts from that exact commit even
//! if the branch advances before Git runs.

use super::model::branch_name;
use crate::{
    Error,
    pull_request::{Input, clean, repository_key, run},
};
use std::{
    collections::HashSet,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

const TIMEOUT: Duration = Duration::from_secs(10);
const LIMIT: usize = 500;
const FORMAT: &str = "%(refname)%00%(objectname)";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BaseBranch {
    pub name: String,
    pub hash: String,
}

impl BaseBranch {
    pub(crate) fn matches(&self, query: &str) -> bool {
        self.name.to_lowercase().contains(query) || self.short_hash().contains(query)
    }

    pub(crate) fn short_hash(&self) -> &str {
        &self.hash[..7.min(self.hash.len())]
    }
}

pub(crate) fn valid_hash(hash: &str) -> bool {
    (40..=64).contains(&hash.len()) && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Lists all local branches in `input`'s repository, newest commit first.
pub(crate) fn list(input: &Input, cancelled: &impl Fn() -> bool) -> crate::Result<Vec<BaseBranch>> {
    let deadline = Instant::now() + TIMEOUT;
    let repo_key = repository_key(input, deadline, cancelled)?;
    if !Path::new(&repo_key).is_absolute() {
        return Err(Error::PrAbsolutePath);
    }
    let mut command = Command::new("git");
    command
        .args(["-c", "core.fsmonitor=false", "--git-dir", &repo_key])
        .args(["for-each-ref", "--sort=-committerdate"])
        .arg(format!("--format={FORMAT}"))
        .arg("refs/heads");
    let (ok, output) = run(&mut command, deadline, cancelled)?;
    if !ok {
        return Err(Error::GitFailed {
            operation: "list base branches",
            details: clean(output.trim()),
        });
    }
    Ok(parse(&output))
}

pub(super) fn parse(output: &str) -> Vec<BaseBranch> {
    let mut seen = HashSet::new();
    output
        .lines()
        .filter_map(|line| {
            let (name, hash) = line.split_once('\0')?;
            let name = branch_name(name.strip_prefix("refs/heads/")?)?;
            let hash = hash.trim();
            if !valid_hash(hash) || !seen.insert(name.clone()) {
                return None;
            }
            Some(BaseBranch {
                name,
                hash: hash.to_owned(),
            })
        })
        .take(LIMIT)
        .collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn parses_local_branches_with_valid_hashes_and_rejects_bad_rows() {
        let sha_a = "0123456789abcdef0123456789abcdef01234567";
        let sha_b = "fedcba9876543210fedcba9876543210fedcba98";
        let output = [
            format!("refs/heads/main\0{sha_a}"),
            format!("refs/heads/feature/x\0{sha_b}"),
            format!("refs/remotes/origin/main\0{sha_a}"),
            format!("refs/heads/-hostile\0{sha_a}"),
            "refs/heads/short\0abc123".to_owned(),
            format!("refs/heads/main\0{sha_b}"),
            "malformed line".to_owned(),
        ]
        .join("\n");
        assert_eq!(
            parse(&output),
            vec![
                BaseBranch {
                    name: "main".into(),
                    hash: sha_a.into(),
                },
                BaseBranch {
                    name: "feature/x".into(),
                    hash: sha_b.into(),
                },
            ]
        );
    }

    #[test]
    fn enforces_limit_on_large_listings() {
        let sha = "0123456789abcdef0123456789abcdef01234567";
        let output: String = (0..600)
            .map(|i| format!("refs/heads/b-{i}\0{sha}\n"))
            .collect();
        assert_eq!(parse(&output).len(), LIMIT);
    }
}
