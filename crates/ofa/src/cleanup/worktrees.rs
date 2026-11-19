//! Worktrees: Herdr workspaces whose pull request is merged, judged by
//! `merged_cleanup`'s own probe and rules; checkouts Git knows that no Herdr
//! workspace uses, listed only; and the stale metadata `git worktree prune`
//! would drop, previewed with `--dry-run`.

use super::{
    Error, Result,
    caches::{CacheSize, size},
    git_ok,
};
use crate::merged_cleanup::{self, Candidate, Skip};
use herdr_client::protocol::ClientShellWorkspace;
use std::{
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// How long sizing one checkout may take.
const SIZE_DEADLINE: Duration = Duration::from_secs(20);
/// How long resolving one checkout's path may take.
const CHECKOUT_DEADLINE: Duration = Duration::from_secs(15);

/// Why a merged worktree is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kept {
    /// Its checkout could not be read, so nothing is known about it.
    CheckFailed,
    /// One of `merged_cleanup`'s refusals.
    Skip(Skip),
}

/// What became of one Herdr workspace on a linked worktree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WorktreeState {
    Kept(Kept),
    /// Its pull request was never looked up, so it is unknown whether it
    /// merged: not the same as nothing to clean.
    NoPrData,
    /// Merged, clean, at the merged head, and no agent busy in it.
    Removable,
}

/// A Herdr workspace on a linked worktree that the drawer shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Worktree {
    /// The user is in this workspace now.
    pub(crate) focused: bool,
    pub(crate) label: String,
    /// The merged pull request's number, when there is one.
    pub(crate) number: Option<u64>,
    /// The checkout, when it could be resolved.
    pub(crate) path: Option<PathBuf>,
    pub(crate) size: Option<CacheSize>,
    pub(crate) state: WorktreeState,
    pub(crate) workspace: String,
}

/// A linked worktree Git knows that no Herdr workspace is on. Listed only;
/// nothing here removes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Unmanaged {
    pub(crate) branch: Option<String>,
    pub(crate) detached: bool,
    pub(crate) locked: bool,
    pub(crate) path: String,
    /// Why Git would prune its metadata, when its directory is gone.
    pub(crate) prunable: Option<String>,
    /// The repository's Git directory.
    pub(crate) repo: String,
    pub(crate) size: Option<CacheSize>,
}

/// What `git worktree prune` would drop in one repository: metadata only.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Prune {
    /// Git's own lines, such as `worktrees/x: gitdir file points to
    /// non-existent location`.
    pub(crate) entries: Vec<String>,
    pub(crate) repo: String,
}

#[derive(Debug, Default)]
pub(crate) struct Worktrees {
    /// Repositories whose worktrees could not be listed.
    pub(crate) failed: Vec<(String, Error)>,
    pub(crate) prune: Vec<Prune>,
    pub(crate) unmanaged: Vec<Unmanaged>,
    pub(crate) workspaces: Vec<Worktree>,
}

/// A merged candidate to check off the UI thread, with the workspace as the
/// snapshot showed it.
#[derive(Clone, Debug)]
pub(crate) struct Job {
    pub(crate) candidate: Candidate,
    pub(crate) focused: bool,
    pub(crate) workspace: ClientShellWorkspace,
}

/// The state `merged_cleanup`'s rules give a probed candidate. The drawer
/// never decides as focused: that answer skips the archive-script check,
/// and a worktree with an archive script must stay out of the drawer.
pub(super) fn judge(
    job: &Job,
    report: Result<&merged_cleanup::Report, &crate::Error>,
) -> WorktreeState {
    let Ok(report) = report else {
        return WorktreeState::Kept(Kept::CheckFailed);
    };
    match merged_cleanup::decide(&job.candidate, report, &job.workspace, false) {
        Ok(_) => WorktreeState::Removable,
        Err(skip) => WorktreeState::Kept(Kept::Skip(skip)),
    }
}

/// Check one candidate with `merged_cleanup`'s probe. Blocking.
pub(super) fn check(job: &Job, flag: &AtomicBool) -> Worktree {
    let cancelled = &|| flag.load(Ordering::Relaxed);
    let report = merged_cleanup::probe(&job.candidate.input, flag);
    let state = judge(job, report.as_ref());
    let path = crate::pull_request::local_checkout(
        &job.candidate.input,
        Instant::now() + CHECKOUT_DEADLINE,
        cancelled,
    )
    .ok()
    .map(PathBuf::from);
    let size = path
        .as_deref()
        .map(|path| size(path, Instant::now() + SIZE_DEADLINE, cancelled));
    Worktree {
        focused: job.focused,
        label: job.workspace.label.clone(),
        number: Some(job.candidate.number),
        path,
        size,
        state,
        workspace: job.candidate.workspace.clone(),
    }
}

/// One entry of `git worktree list --porcelain -z`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Listed {
    pub(super) bare: bool,
    pub(super) branch: Option<String>,
    pub(super) detached: bool,
    pub(super) locked: bool,
    pub(super) path: String,
    pub(super) prunable: Option<String>,
}

pub(super) fn list_args() -> [&'static str; 4] {
    ["worktree", "list", "--porcelain", "-z"]
}

pub(super) fn prune_args() -> [&'static str; 4] {
    ["worktree", "prune", "--dry-run", "--verbose"]
}

/// Entries of `git worktree list --porcelain -z`, in Git's order: the main
/// worktree first. An entry whose path is not UTF-8 is dropped.
pub(super) fn parse_list(stdout: &[u8]) -> Vec<Listed> {
    let mut listed = Vec::new();
    let mut current: Option<Listed> = None;
    let mut valid = true;
    for field in stdout.split(|byte| *byte == 0) {
        if field.is_empty() {
            if let Some(entry) = current.take().filter(|_| valid) {
                listed.push(entry);
            }
            valid = true;
            continue;
        }
        let Ok(field) = std::str::from_utf8(field) else {
            valid = false;
            continue;
        };
        let (key, value) = field.split_once(' ').unwrap_or((field, ""));
        if key == "worktree" {
            if let Some(entry) = current.take().filter(|_| valid) {
                listed.push(entry);
            }
            current = Some(Listed {
                path: value.to_owned(),
                ..Listed::default()
            });
            continue;
        }
        let Some(entry) = current.as_mut() else {
            continue;
        };
        match key {
            "bare" => entry.bare = true,
            "branch" => {
                entry.branch = Some(
                    value
                        .strip_prefix("refs/heads/")
                        .unwrap_or(value)
                        .to_owned(),
                );
            }
            "detached" => entry.detached = true,
            "locked" => entry.locked = true,
            "prunable" => entry.prunable = Some(value.to_owned()),
            _ => {}
        }
    }
    listed.extend(current.filter(|_| valid));
    listed
}

/// The linked worktrees no Herdr workspace is on: not the main worktree, not
/// bare, not on a branch a workspace of this repository has, and holding no
/// workspace's directory.
pub(super) fn unmanaged<'a>(
    listed: &'a [Listed],
    branches: &[&str],
    directories: &[&Path],
) -> impl Iterator<Item = &'a Listed> {
    listed.iter().skip(1).filter(move |entry| {
        !entry.bare
            && !entry
                .branch
                .as_deref()
                .is_some_and(|branch| branches.contains(&branch))
            && !directories
                .iter()
                .any(|directory| directory.starts_with(&entry.path))
    })
}

/// What `git worktree prune --dry-run --verbose` printed, on stderr, one
/// `Removing …` line per worktree whose metadata it would drop.
pub(super) fn parse_prune(stderr: &str) -> Vec<String> {
    stderr
        .lines()
        .filter_map(|line| line.trim().strip_prefix("Removing "))
        .map(crate::pull_request::clean)
        .collect()
}

/// One repository's worktree list. Blocking.
pub(super) fn list(repo: &str) -> Result<Vec<Listed>> {
    Ok(parse_list(&git_ok(repo, &list_args(), "list worktrees")?))
}

/// One repository's prune preview. Blocking; `--dry-run` writes nothing.
pub(super) fn prune_preview(repo: &str) -> Result<Prune> {
    let output = super::git(repo, &prune_args(), "preview pruning worktrees")?;
    if !output.status.success() {
        return Err(Error::Failed {
            program: "git",
            operation: "preview pruning worktrees",
            details: crate::process::complaint(&output.stderr),
        });
    }
    Ok(Prune {
        entries: parse_prune(&String::from_utf8_lossy(&output.stderr)),
        repo: repo.to_owned(),
    })
}

/// [`Unmanaged`] for a listed worktree, with its size when its directory is
/// there. Blocking.
pub(super) fn describe(repo: &str, entry: &Listed, cancelled: &impl Fn() -> bool) -> Unmanaged {
    let size = entry.prunable.is_none().then(|| {
        size(
            Path::new(&entry.path),
            Instant::now() + SIZE_DEADLINE,
            cancelled,
        )
    });
    Unmanaged {
        branch: entry.branch.clone(),
        detached: entry.detached,
        locked: entry.locked,
        path: entry.path.clone(),
        prunable: entry.prunable.clone(),
        repo: repo.to_owned(),
        size,
    }
}
