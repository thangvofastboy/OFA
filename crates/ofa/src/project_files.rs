//! The files of a checkout, with what Git says changed in each: the tracked
//! ones and the untracked ones that are not ignored, listed once and read
//! on a worker. Only names and change marks come from Git; a file's text is
//! read when the user opens it, through the code view.
use crate::git;
use std::time::{Duration, Instant};

#[cfg(test)]
mod tests;

const TIMEOUT: Duration = Duration::from_secs(15);
/// Files listed at most; a larger checkout is cut and says so. High enough
/// for any real project: the tree and the file list draw only the rows in
/// view, so this bounds memory (some tens of megabytes), not drawing.
pub(crate) const MAX_FILES: usize = 200_000;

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
    /// `path` lowercased once here, so a filter does not lowercase every path
    /// on every frame.
    pub(crate) lower: String,
    pub(crate) change: Option<Change>,
    /// Lines added and removed since the last commit, when Git counted them:
    /// none for an untracked or binary file.
    pub(crate) lines: Option<(u32, u32)>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Listing {
    pub(crate) files: Vec<Entry>,
    /// Whether more files exist than `files` holds.
    pub(crate) truncated: bool,
    pub(crate) changed: usize,
    /// The files with changes staged for the next commit.
    pub(crate) staged: std::collections::HashSet<String>,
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

/// `path -> (added, removed)` from `git diff --numstat -z`. A binary file
/// reports `-` and is left out; a rename names its new path.
pub(crate) fn parse_numstat(text: &str) -> std::collections::HashMap<String, (u32, u32)> {
    let mut found = std::collections::HashMap::new();
    let mut fields = text.split('\0');
    while let Some(entry) = fields.next() {
        let mut parts = entry.splitn(3, '\t');
        let (Some(added), Some(removed), Some(path)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        // A rename leaves the path empty and follows with its old and new paths.
        let path = if path.is_empty() {
            fields.next();
            fields.next().unwrap_or_default()
        } else {
            path
        };
        if let (Ok(added), Ok(removed)) = (added.parse(), removed.parse())
            && !path.is_empty()
        {
            found.insert(path.to_owned(), (added, removed));
        }
    }
    found
}

/// The paths of `git status --porcelain -z` with a change in the index:
/// staged for the next commit.
pub(crate) fn parse_staged(text: &str) -> std::collections::HashSet<String> {
    let mut found = std::collections::HashSet::new();
    let mut fields = text.split('\0');
    while let Some(entry) = fields.next() {
        let Some(index) = entry.chars().next() else {
            continue;
        };
        if index == 'R' || index == 'C' {
            fields.next();
        }
        if !matches!(index, ' ' | '?' | '!')
            && let Some(path) = entry.get(3..).filter(|path| !path.is_empty())
        {
            found.insert(path.to_owned());
        }
    }
    found
}

/// At most `max` of `paths`, in order, cutting the unchanged ones first: a
/// change past the cut would be the one thing the user came to see. When the
/// changed ones alone exceed `max`, the first `max` of them are kept.
pub(crate) fn cut(paths: Vec<&str>, changed: impl Fn(&str) -> bool, max: usize) -> Vec<&str> {
    let changed_count = paths.iter().filter(|path| changed(path)).count();
    let mut room = max.saturating_sub(changed_count);
    let mut kept = 0;
    paths
        .into_iter()
        .filter(|path| {
            let keep = kept < max
                && (changed(path)
                    || (room > 0 && {
                        room -= 1;
                        true
                    }));
            kept += usize::from(keep);
            keep
        })
        .collect()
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
    // Counted only when something changed, and not at all before the first
    // commit, when there is no HEAD to compare with.
    let lines = if changes.is_empty() {
        std::collections::HashMap::new()
    } else {
        git::git(
            checkout,
            &["diff", "--numstat", "-z", "HEAD"],
            "count changed lines",
            deadline,
            &never,
        )
        .map(|text| parse_numstat(&text))
        .unwrap_or_default()
    };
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
        paths = cut(paths, |path| changes.contains_key(path), MAX_FILES);
    }
    let files: Vec<Entry> = paths
        .into_iter()
        .map(|path| Entry {
            path: path.to_owned(),
            lower: path.to_lowercase(),
            change: changes.get(path).copied(),
            lines: lines.get(path).copied(),
        })
        .collect();
    Ok(Listing {
        files,
        truncated,
        changed,
        staged: parse_staged(&status),
    })
}
