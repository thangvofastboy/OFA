//! The files of a checkout, with what Git says changed in each: the tracked
//! ones and the untracked ones that are not ignored, listed once and read
//! on a worker. Only names and change marks come from Git; a file's text is
//! read when the user opens it, through the code view.
use crate::git;
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

const TIMEOUT: Duration = Duration::from_secs(15);
/// Files listed at most; a larger checkout is cut and says so.
pub(crate) const MAX_FILES: usize = 5_000;

/// How Git sees a file: in the index, in the working tree, or both.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    Modified,
    Added,
    Deleted,
    Renamed,
    Untracked,
    Conflicted,
}

impl Change {
    /// The one-letter mark a row shows.
    pub(crate) fn mark(self) -> &'static str {
        match self {
            Self::Modified => "M",
            Self::Added => "A",
            Self::Deleted => "D",
            Self::Renamed => "R",
            Self::Untracked => "?",
            Self::Conflicted => "!",
        }
    }

    /// From the two columns of `git status --porcelain`.
    fn from_codes(index: char, worktree: char) -> Option<Self> {
        let codes = [index, worktree];
        if codes.contains(&'U')
            || (index == 'A' && worktree == 'A')
            || (index == 'D' && worktree == 'D')
        {
            return Some(Self::Conflicted);
        }
        if index == '?' || worktree == '?' {
            return Some(Self::Untracked);
        }
        if codes.contains(&'D') {
            return Some(Self::Deleted);
        }
        if codes.contains(&'R') || codes.contains(&'C') {
            return Some(Self::Renamed);
        }
        if codes.contains(&'A') {
            return Some(Self::Added);
        }
        if codes.contains(&'M') || codes.contains(&'T') {
            return Some(Self::Modified);
        }
        None
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    /// Relative to the checkout, with `/` separators.
    pub(crate) path: String,
    pub(crate) change: Option<Change>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Listing {
    pub(crate) files: Vec<Entry>,
    /// Whether more files exist than `files` holds.
    pub(crate) truncated: bool,
    pub(crate) changed: usize,
}

/// The `path -> change` pairs of `git status --porcelain -z`. A rename or copy
/// is followed by its original path, which is skipped.
pub(crate) fn parse_status(text: &str) -> Vec<(String, Change)> {
    let mut found = Vec::new();
    let mut fields = text.split('\0');
    while let Some(entry) = fields.next() {
        let mut codes = entry.chars();
        let (Some(index), Some(worktree)) = (codes.next(), codes.next()) else {
            continue;
        };
        let Some(path) = entry.get(3..).filter(|path| !path.is_empty()) else {
            continue;
        };
        if index == 'R' || index == 'C' {
            fields.next();
        }
        if let Some(change) = Change::from_codes(index, worktree) {
            found.push((path.to_owned(), change));
        }
    }
    found
}

/// Every file of the checkout at `checkout`, sorted by path, with the change
/// Git reports for each. Blocks on Git: call it from a worker.
pub(crate) fn read(checkout: &str) -> crate::Result<Listing> {
    let deadline = Instant::now() + TIMEOUT;
    let never = || false;
    let tracked = git::git(
        checkout,
        &[
            "ls-files",
            "-z",
            "--cached",
            "--others",
            "--exclude-standard",
        ],
        "list project files",
        deadline,
        &never,
    )?;
    let status = git::git(
        checkout,
        // `all` names each untracked file; `normal` would fold a new
        // directory into one `dir/` entry that matches none of the listed files.
        &["status", "--porcelain", "--untracked-files=all", "-z"],
        "read file changes",
        deadline,
        &never,
    )?;
    let changes: std::collections::HashMap<String, Change> =
        parse_status(&status).into_iter().collect();
    let mut paths: Vec<&str> = tracked
        .split('\0')
        .filter(|path| !path.is_empty())
        .collect();
    paths.sort_unstable();
    paths.dedup();
    let truncated = paths.len() > MAX_FILES;
    let changed = paths
        .iter()
        .filter(|path| changes.contains_key(**path))
        .count();
    if truncated {
        // Cut the unchanged files first: a change past the cut would be the
        // one thing the user came to see.
        let mut room = MAX_FILES.saturating_sub(changed);
        paths.retain(|path| {
            changes.contains_key(*path) || {
                room = room.saturating_sub(1);
                room > 0
            }
        });
    }
    let files: Vec<Entry> = paths
        .into_iter()
        .map(|path| Entry {
            path: path.to_owned(),
            change: changes.get(path).copied(),
        })
        .collect();
    Ok(Listing {
        files,
        truncated,
        changed,
    })
}
