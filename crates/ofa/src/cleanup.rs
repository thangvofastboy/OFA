//! Finding what can be cleaned up on this machine: worktrees of merged pull
//! requests, rebuildable build caches in the checkouts Herdr knows, and
//! Docker leftovers, and removing what the user picked from them. The scan
//! only reads: every program it runs gets its arguments from a pure function
//! in its group's module, so a test can prove none of them writes. Every
//! command that removes lives in `remove`, which accepts only what a scan
//! offered and checks each item again first.

pub(crate) mod ai_pick;
mod caches;
mod docker;
mod home;
mod overview;
mod phone;
pub(crate) mod polkit;
mod remove;
mod report;
mod scan;
mod state;
mod system;
mod worktrees;

pub(crate) use ai_pick::{AiCandidate, AiPickResult, AiPickSource};
pub(crate) use caches::CacheSize;
pub(crate) use docker::{Docker, DockerItems, Unavailable};
pub(crate) use home::{Entry as HomeEntry, Scope as HomeScope};
pub(crate) use overview::{
    Availability, Bound, CacheLine, DockerLine, EntryLine, Group, ItemKind, ItemRef, KeptBecause,
    MAX_ENTRY_LINES, MAX_LINES, Mark, Overview, Size, SystemNote, Total, Verdict, WorktreeLine,
    bound, clip, inside,
};
pub(crate) use phone::{
    MAX_PHONE_IDS, PHONE_DELAY_SECS, PhoneLine, PhoneRefusal, PhoneRefused, PhoneRequest,
    PhoneView, ScanRef,
};
pub(crate) use remove::{
    Changed, Error as RemoveError, Freed, Item, Outcome, Probed, Progress as RemoveProgress,
    Reason, Refused, Requested, Selection, Skipped, Target, WorkspaceJob, confirmed,
    probe_workspace, prompts, remove, verdict,
};
pub(crate) use report::{FreedByGroup, Group as FreedGroup, MountChange, RunSpace, Snapshot};
pub(crate) use scan::{Input, Phase, Report, Step, scan};
pub(crate) use state::{
    FailureKind, GroupFreed, MAX_STAYED, RemovalStage, Removed, RunSummary, SpaceChange, State,
    Stayed,
};
pub(crate) use system::{Entry as SystemEntry, Part as SystemPart};
pub(crate) use worktrees::{Kept, WorktreeState};
/// What the drawer's tests need to build reports by hand.
#[cfg(test)]
pub(crate) mod fixtures {
    pub(crate) use super::{
        caches::Cache,
        docker::{Container, Image, Volume},
        home::FileId,
        overview::MAX_ENTRY_LINES,
        system::{Package, Snap},
        worktrees::{Prune, Unmanaged, Worktree},
    };
}

use serde::{Deserialize, Serialize};
use std::{path::PathBuf, time::Duration};

/// Kinds of directory a build or a package manager makes again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Kind {
    // keep-sorted start
    /// `target/` beside `Cargo.toml`, tagged by Cargo.
    Cargo,
    /// `.gradle/` beside `settings.gradle*`.
    Gradle,
    /// `build/` beside `build.gradle*`.
    GradleBuild,
    /// `node_modules/` beside `package.json`.
    Node,
    /// `__pycache__/`, which only Python writes.
    Python,
    // keep-sorted end
}

/// Directories a build or a package manager makes again, by name. A worktree
/// keeps ignored files under any of them without counting them as precious;
/// only those with a kind are offered for cleaning, and only after their
/// kind's marker is found.
pub(crate) const REBUILDABLE: &[(&str, Option<Kind>)] = &[
    // keep-sorted start
    (".gradle", Some(Kind::Gradle)),
    (".next", None),
    (".turbo", None),
    ("__pycache__", Some(Kind::Python)),
    ("build", Some(Kind::GradleBuild)),
    ("dist", None),
    ("node_modules", Some(Kind::Node)),
    ("target", Some(Kind::Cargo)),
    // keep-sorted end
];

/// Whether `name` is a rebuildable directory name.
pub(crate) fn rebuildable(name: &str) -> bool {
    REBUILDABLE.iter().any(|(known, _)| *known == name)
}

/// The most of one program's output kept.
const MAX_OUTPUT: usize = 4 * 1024 * 1024;
/// How long one Git command may take.
const GIT_TIMEOUT: Duration = Duration::from_secs(15);

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("the scan was cancelled")]
    Cancelled,
    #[error("{program} could not {operation}: {details}")]
    Failed {
        program: &'static str,
        operation: &'static str,
        details: String,
    },
    #[error(transparent)]
    Home(#[from] home::Error),
    #[error("{program} printed output that was not understood while trying to {operation}")]
    Output {
        program: &'static str,
        operation: &'static str,
    },
    #[error("could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Remove(#[from] remove::Error),
    #[error("{program} could not {operation}")]
    Run {
        program: &'static str,
        operation: &'static str,
        #[source]
        source: crate::process::Error,
    },
    #[error(transparent)]
    System(#[from] system::Error),
    // keep-sorted end
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Git's read-only arguments for `checkout`: no file monitor, no optional
/// locks, and run there, since `run_bounded` starts in the temp directory.
fn git_args<'a>(checkout: &'a str, args: &[&'a str]) -> Vec<&'a str> {
    let mut all = vec![
        "-c",
        "core.fsmonitor=false",
        "--no-optional-locks",
        "-C",
        checkout,
    ];
    all.extend_from_slice(args);
    all
}

/// Runs Git read-only in `checkout` with untranslated messages.
fn git(checkout: &str, args: &[&str], operation: &'static str) -> Result<crate::process::Output> {
    git_input(checkout, args, "", operation)
}

/// [`git`] fed `input`.
fn git_input(
    checkout: &str,
    args: &[&str],
    input: &str,
    operation: &'static str,
) -> Result<crate::process::Output> {
    crate::process::run_bounded(
        "git",
        git_args(checkout, args),
        [("LC_ALL", "C"), ("GIT_OPTIONAL_LOCKS", "0")],
        input,
        GIT_TIMEOUT,
        MAX_OUTPUT,
    )
    .map_err(|source| Error::Run {
        program: "git",
        operation,
        source,
    })
}

/// [`git`] that must succeed, with its standard output.
fn git_ok(checkout: &str, args: &[&str], operation: &'static str) -> Result<Vec<u8>> {
    let output = git(checkout, args, operation)?;
    if !output.status.success() {
        return Err(Error::Failed {
            program: "git",
            operation,
            details: crate::process::complaint(&output.stderr),
        });
    }
    if output.truncated {
        return Err(Error::Output {
            program: "git",
            operation,
        });
    }
    Ok(output.stdout)
}

#[cfg(test)]
mod tests;
