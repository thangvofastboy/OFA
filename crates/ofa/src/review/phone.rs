//! A checkout's changes as the phone shows them, uncommitted for the focused
//! one or since a base for an agent task's worktree: each
//! file with its line counts, and the lines of as many files as fit a small
//! budget, so the answer stays a few hundred kilobytes whatever the change.
//! Runs Git, so it belongs off the UI thread.
use super::diff::{self, Body, Kind, Request, Scope};
use crate::pull_request::Input;
use serde::Serialize;
use std::collections::HashMap;

/// Files listed at most; the rest are only counted.
pub(crate) const MAX_FILES: usize = 300;
/// Diff lines sent in all; files past it are listed without lines.
pub(crate) const MAX_LINES: usize = 4000;
/// Characters kept of one line.
pub(crate) const MAX_CHARS: usize = 400;

#[derive(Debug, Serialize)]
pub(crate) struct Changes {
    pub branch: String,
    pub files: Vec<File>,
    /// Files changed past `MAX_FILES`, not listed.
    pub more: usize,
}

#[derive(Debug, Serialize)]
pub(crate) struct File {
    pub path: String,
    pub old_path: Option<String>,
    /// `M`, `A`, `D` or `R`.
    pub status: &'static str,
    pub added: Option<u32>,
    pub removed: Option<u32>,
    /// The diff, or `None` when it is binary, too large, or past the budget.
    pub lines: Option<Vec<Row>>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Row {
    /// `@` for a hunk header, `+`, `-`, a space for context, `\` for Git's remarks.
    pub kind: &'static str,
    pub text: String,
}

pub(crate) fn changes(input: &Input) -> crate::Result<Changes> {
    changes_in(input, Scope::Uncommitted)
}

/// `input`'s changes in `scope`, such as an agent task's work since the
/// commit it started from, within the same budget.
pub(crate) fn changes_in(input: &Input, scope: Scope) -> crate::Result<Changes> {
    let loaded = diff::load(input, scope, None, false)?;
    let files = &loaded.diff.files;
    let shown = files.len().min(MAX_FILES);
    // Counted lines decide which files are read; context lines come on top,
    // and `rows` cuts the total to the budget whatever was read.
    let mut budget = MAX_LINES as u64;
    let requests: Vec<Request> = files[..shown]
        .iter()
        .enumerate()
        .filter(|(_, file)| file.body == Body::Pending)
        .filter(|(_, file)| {
            let lines = u64::from(file.added.unwrap_or(0)) + u64::from(file.removed.unwrap_or(0));
            let fits = lines <= budget;
            if fits {
                budget -= lines;
            }
            fits
        })
        .map(|(index, file)| Request::of(index, file))
        .collect();
    let mut bodies: HashMap<usize, Body> = diff::bodies(&loaded.source, &requests, false)
        .into_iter()
        .collect();
    let mut left = MAX_LINES;
    let files = files[..shown]
        .iter()
        .enumerate()
        .map(|(index, file)| File {
            path: file.path.clone(),
            old_path: file.old_path.clone(),
            status: file.status.letter(),
            added: file.added,
            removed: file.removed,
            lines: match bodies.remove(&index) {
                Some(Body::Loaded(lines)) => rows(&lines, &mut left),
                _ => None,
            },
        })
        .collect();
    Ok(Changes {
        branch: input.branch.clone(),
        files,
        more: loaded.diff.files.len() - shown,
    })
}

/// A file's lines while `left` lasts; `None` once it is spent.
fn rows(lines: &diff::Lines, left: &mut usize) -> Option<Vec<Row>> {
    if *left == 0 || lines.len() > *left {
        return None;
    }
    *left -= lines.len();
    Some(
        lines
            .iter()
            .map(|line| Row {
                kind: match line.kind {
                    Kind::Hunk => "@",
                    Kind::Added => "+",
                    Kind::Removed => "-",
                    Kind::Context => " ",
                    Kind::Meta => "\\",
                },
                text: lines.text_of(line).chars().take(MAX_CHARS).collect(),
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests;
