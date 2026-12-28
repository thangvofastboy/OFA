//! Finding what can be cleaned up on this machine: worktrees of merged pull
//! requests, rebuildable build caches in the checkouts Herdr knows, and
//! Docker leftovers, and removing what the user picked from them. The scan
//! only reads: every program it runs gets its arguments from a pure function
//! in its group's module, so a test can prove none of them writes. Its one
//! write is a file of its own, the running Docker containers' activity
//! samples in OFA's state directory (`docker/activity.rs`). Every command
//! that removes, or stops a running container, lives in `remove`, which
//! accepts only what a scan offered and checks each item again first.

pub(crate) mod ai_pick;
pub(crate) mod auto;
mod caches;
mod docker;
mod home;
mod overview;
mod phone;
mod pin;
pub(crate) mod polkit;
mod projects;
mod remote;
mod remove;
mod report;
mod scan;
mod state;
mod system;
mod worktrees;

pub(crate) use ai_pick::{AiCandidate, AiPickResult, AiPickSource};
pub(crate) use caches::CacheSize;
#[cfg(target_os = "linux")]
pub(crate) use docker::local_units as local_docker_units;
#[cfg(test)]
pub(crate) use docker::running::Labels as DockerLabels;
pub(crate) use docker::{
    Docker, DockerItems, Unavailable,
    running::{
        Inspected as DockerContainer, RunningPolicy, RunningUnit, TaskWorktrees,
        Unit as DockerUnit, Why, excluded as docker_excluded, normalise as normalise_path,
        wanted_up as docker_wanted_up,
    },
};
pub(crate) use home::{Entry as HomeEntry, PLAYWRIGHT_BROWSERS, PNPM_STORE, Scope as HomeScope};
pub(crate) use overview::{
    Availability, Bound, CacheLine, DockerLine, EntryLine, Group, ItemKind, ItemRef, KeptBecause,
    MAX_ENTRY_LINES, MAX_LINES, Mark, Overview, RunningWhy, Size, SystemNote, Total, Verdict,
    WorktreeLine, bound, cache_open, clip, inside, open_for, running_open, worktree_open,
};
pub(crate) use phone::{
    MAX_PHONE_IDS, PHONE_DELAY_SECS, PhoneLine, PhoneRefusal, PhoneRefused, PhoneRequest,
    PhoneView, ScanRef,
};
pub(crate) use pin::{Drift, RunPin};
pub(crate) use remote::{
    DeviceId as RemoteDeviceId, DockerPin, DockerSkipped, Error as RemoteError,
    Failure as RemoteFailure, Item as RemoteItem, Refused as RemoteRefused, Run as RemoteRun,
    Scanned as RemoteScanned, Trigger as RemoteTrigger, Why as RemoteWhy,
    offered as remote_offered, scan as scan_remote,
};
#[cfg(test)]
pub(crate) use remote::{
    Removed as RemoteRemoved, remove_through as remove_remote_through,
    scan_with as scan_remote_with,
};
pub(crate) use remove::{
    Changed, Error as RemoveError, Freed, Item, Outcome, Probed, Progress as RemoveProgress,
    Reason, Refused, Requested, Selection, Skipped, Target, WorkspaceJob, confirmed,
    probe_workspace, prompts, remove, verdict,
};
#[cfg(target_os = "linux")]
pub(crate) use remove::{StopError, stop_checked as stop_docker_unit};
pub(crate) use report::{FreedByGroup, Group as FreedGroup, MountChange, RunSpace, Snapshot};
pub(crate) use scan::{Input, Phase, Report, Step, scan};
pub(crate) use state::{
    FailureKind, GroupFreed, MAX_STAYED, RemovalStage, Removed, RunSummary, SpaceChange, StartedBy,
    State, Stayed, THIS_COMPUTER,
};
pub(crate) use system::{Entry as SystemEntry, Part as SystemPart};
pub(crate) use worktrees::{Kept, WorktreeState};
/// What the drawer's tests need to build reports by hand.
#[cfg(test)]
pub(crate) mod fixtures {
    pub(crate) use super::{
        caches::Cache,
        docker::{
            Container, Image, Volume,
            running::{Inspected, Labels, Unit},
        },
        home::FileId,
        overview::MAX_ENTRY_LINES,
        system::{Package, Snap},
        worktrees::{Prune, Unmanaged, Worktree},
    };

    /// The most items one batch of an unattended removal sends.
    pub(crate) const AUTO_REMOTE_BATCH: usize = super::remote::AUTO_REMOTE_BATCH;

    /// An item an SSH device's scan could offer.
    pub(crate) fn remote_item(item: super::RemoteItem) -> super::Item {
        super::Item::remote(item)
    }

    /// The remote table's row `name`: its number and its folder's suffix.
    pub(crate) fn remote_row(name: &str) -> (usize, &'static str) {
        let Some(row) = super::remote::row_of(name) else {
            panic!("no remote row {name}");
        };
        row
    }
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
    /// `coverage/` beside `package.json`, holding a coverage report.
    Coverage,
    /// `dist/` beside `package.json`; offered only where Git ignores it.
    Dist,
    /// `.gradle/` beside `settings.gradle*`.
    Gradle,
    /// `build/` beside `build.gradle*`.
    GradleBuild,
    /// `.mypy_cache/`, tagged as a cache directory.
    MypyCache,
    /// `.next/` beside `package.json`.
    Next,
    /// `node_modules/` beside `package.json`.
    Node,
    /// `.parcel-cache/` beside `package.json`.
    ParcelCache,
    /// `.pytest_cache/`, tagged as a cache directory.
    PytestCache,
    /// `__pycache__/`, which only Python writes.
    Python,
    /// `.ruff_cache/`, tagged as a cache directory.
    RuffCache,
    /// `.tox/` beside a tox configuration.
    Tox,
    /// `.turbo/` beside `turbo.json` or `package.json`.
    Turbo,
    /// `.venv/` holding `pyvenv.cfg`; it may hold packages installed by hand.
    Venv,
    // keep-sorted end
}

impl Kind {
    /// Whether one may start ticked. What may hold something made by hand
    /// (a venv's packages, a release in `dist/`, a coverage report, tox's
    /// environments) never does.
    pub(crate) fn ticked(self) -> bool {
        match self {
            Self::Coverage | Self::Dist | Self::Tox | Self::Venv => false,
            Self::Cargo
            | Self::Gradle
            | Self::GradleBuild
            | Self::MypyCache
            | Self::Next
            | Self::Node
            | Self::ParcelCache
            | Self::PytestCache
            | Self::Python
            | Self::RuffCache
            | Self::Turbo => true,
        }
    }

    /// Whether one may be offered outside a repository, on its marker
    /// alone. `build/` and `dist/` are names too common to trust without
    /// Git ignoring them.
    #[cfg_attr(not(unix), allow(dead_code, reason = "only Unix removes caches"))]
    pub(crate) fn outside_repo(self) -> bool {
        match self {
            Self::Dist | Self::GradleBuild => false,
            Self::Cargo
            | Self::Coverage
            | Self::Gradle
            | Self::MypyCache
            | Self::Next
            | Self::Node
            | Self::ParcelCache
            | Self::PytestCache
            | Self::Python
            | Self::RuffCache
            | Self::Tox
            | Self::Turbo
            | Self::Venv => true,
        }
    }
}

/// Each directory name a project artifact has, and its kind. A name is
/// offered only after its kind's marker is found.
pub(crate) const ARTIFACTS: &[(&str, Kind)] = &[
    // keep-sorted start
    (".gradle", Kind::Gradle),
    (".mypy_cache", Kind::MypyCache),
    (".next", Kind::Next),
    (".parcel-cache", Kind::ParcelCache),
    (".pytest_cache", Kind::PytestCache),
    (".ruff_cache", Kind::RuffCache),
    (".tox", Kind::Tox),
    (".turbo", Kind::Turbo),
    (".venv", Kind::Venv),
    ("__pycache__", Kind::Python),
    ("build", Kind::GradleBuild),
    ("coverage", Kind::Coverage),
    ("dist", Kind::Dist),
    ("node_modules", Kind::Node),
    ("target", Kind::Cargo),
    // keep-sorted end
];

/// Directories a build or a package manager makes again, by name. A merged
/// worktree keeps ignored files under any of them without counting them as
/// precious. Deliberately narrower than [`ARTIFACTS`]: a hand-built `.venv`,
/// `.tox` or `coverage` report must still keep its worktree.
pub(crate) const REBUILDABLE: &[&str] = &[
    // keep-sorted start
    ".gradle",
    ".next",
    ".turbo",
    "__pycache__",
    "build",
    "dist",
    "node_modules",
    "target",
    // keep-sorted end
];

/// Whether `name` is a rebuildable directory name.
pub(crate) fn rebuildable(name: &str) -> bool {
    REBUILDABLE.contains(&name)
}

/// Whether `name` could be a Docker container's or compose project's name,
/// as `[cleanup] docker_keep` must hold.
pub(crate) fn valid_docker_name(name: &str) -> bool {
    docker::valid_name(name)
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
    #[error(transparent)]
    Projects(#[from] projects::Error),
    #[error("could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error(transparent)]
    Remote(#[from] remote::Error),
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

/// What Git itself clears before it runs in another repository
/// (`git rev-parse --local-env-vars`): each points it at a repository,
/// index or object store other than the one `-C` names. Inherited from
/// OFA's own environment, one would make Git answer for that other one.
const GIT_LOCAL_ENV: &[&str] = &[
    // keep-sorted start
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
    "GIT_CONFIG",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
    "GIT_DIR",
    "GIT_GRAFT_FILE",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_INTERNAL_SUPER_PREFIX",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PREFIX",
    "GIT_REPLACE_REF_BASE",
    "GIT_SHALLOW_FILE",
    "GIT_WORK_TREE",
    // keep-sorted end
];

/// Git with `args`, untranslated, taking no optional locks, run from the
/// temp directory and without [`GIT_LOCAL_ENV`].
fn git_command(
    args: impl IntoIterator<Item = impl AsRef<std::ffi::OsStr>>,
) -> std::process::Command {
    let mut command = std::process::Command::new("git");
    command
        .args(args)
        .envs([("LC_ALL", "C"), ("GIT_OPTIONAL_LOCKS", "0")])
        .current_dir(std::env::temp_dir());
    for name in GIT_LOCAL_ENV {
        command.env_remove(name);
    }
    command
}

/// [`git`] fed `input`.
fn git_input(
    checkout: &str,
    args: &[&str],
    input: &str,
    operation: &'static str,
) -> Result<crate::process::Output> {
    crate::process::run_command(
        git_command(git_args(checkout, args)),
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
