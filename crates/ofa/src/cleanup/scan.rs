//! One scan over every group. [`Input`] is built on the UI thread from the
//! local daemon's snapshot and the pull request cache, which cannot leave
//! that thread; [`scan`] then runs on a thread of its own with only it.

use super::{
    Error, Result,
    caches::{self, Caches},
    docker::{
        self, Docker,
        running::{self, RunningPolicy},
    },
    git_ok,
    home::{self, Home},
    projects,
    system::{self, System},
    worktrees::{self, Job, Worktree, WorktreeState, Worktrees},
};
use crate::{
    merged_cleanup,
    pull_request::{self, Origin, PullRequest},
};
use chrono::{DateTime, Utc};
use herdr_client::protocol::ClientShellSnapshot;
use serde::{Deserialize, Serialize};
use std::{
    ops::Deref,
    path::{Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};

/// How long the walk and sizing of one checkout may take.
const ROOT_DEADLINE: Duration = Duration::from_secs(60);

/// One repository the workspaces are in, by its Git directory, with the
/// branches its workspaces are on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Repository {
    pub(crate) branches: Vec<String>,
    pub(crate) key: String,
}

/// What a scan needs from the UI thread. Only ever build it from the local
/// endpoint's snapshot: a remote daemon's paths are not this machine's.
#[derive(Clone, Debug, Default)]
pub(crate) struct Input {
    /// Workspace directories, which keep their worktree managed and whose
    /// checkouts are scanned for caches.
    pub(crate) directories: Vec<PathBuf>,
    /// Merged candidates to check.
    pub(crate) jobs: Vec<Job>,
    /// Linked worktrees whose pull request was never looked up.
    pub(crate) no_pr_data: Vec<Worktree>,
    pub(crate) repositories: Vec<Repository>,
    /// Which running Docker containers may be offered to stop; the
    /// window sets it from `[cleanup]`, so the scan never reads the config.
    pub(crate) running: RunningPolicy,
}

impl Input {
    /// `pull_request` reads a cached pull request, as for
    /// `merged_cleanup::candidates`; `looked_up` says whether a checkout
    /// was looked up at all, so "no pull request" and "not known yet" stay
    /// apart.
    pub(crate) fn new<R: Deref<Target = PullRequest>>(
        snapshot: &ClientShellSnapshot,
        pull_request: impl Fn(&pull_request::Input) -> Option<R>,
        looked_up: impl Fn(&pull_request::Input) -> bool,
    ) -> Self {
        let focused = snapshot.focused_workspace_id.as_deref();
        let jobs = merged_cleanup::candidates(snapshot, &pull_request)
            .filter_map(|candidate| {
                let workspace = snapshot
                    .workspaces
                    .iter()
                    .find(|workspace| workspace.workspace_id == candidate.workspace)?;
                Some(Job {
                    focused: focused == Some(candidate.workspace.as_str()),
                    workspace: workspace.clone(),
                    candidate,
                })
            })
            .collect();
        let no_pr_data = snapshot
            .workspaces
            .iter()
            .filter(|workspace| {
                workspace
                    .worktree
                    .as_ref()
                    .is_some_and(|tree| tree.is_linked_worktree)
            })
            .filter(|workspace| {
                pull_request::workspace_input(workspace, &Origin::Local)
                    .is_ok_and(|input| !looked_up(&input))
            })
            .map(|workspace| Worktree {
                focused: focused == Some(workspace.workspace_id.as_str()),
                label: workspace.label.clone(),
                number: None,
                path: None,
                size: None,
                state: WorktreeState::NoPrData,
                workspace: workspace.workspace_id.clone(),
            })
            .collect();
        let mut repositories: Vec<Repository> = Vec::new();
        for workspace in &snapshot.workspaces {
            let Some(tree) = workspace
                .worktree
                .as_ref()
                .filter(|tree| Path::new(&tree.key).is_absolute())
            else {
                continue;
            };
            let index = match repositories.iter().position(|repo| repo.key == tree.key) {
                Some(index) => index,
                None => {
                    repositories.push(Repository {
                        branches: Vec::new(),
                        key: tree.key.clone(),
                    });
                    repositories.len() - 1
                }
            };
            if let Some(branch) = &workspace.branch {
                repositories[index].branches.push(branch.clone());
            }
        }
        let directories = snapshot
            .workspaces
            .iter()
            .map(|workspace| PathBuf::from(&workspace.new_workspace_cwd))
            .filter(|directory| directory.is_absolute())
            .collect();
        Self {
            directories,
            jobs,
            no_pr_data,
            repositories,
            running: RunningPolicy::default(),
        }
    }
}

/// The groups in the order they are scanned and shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Phase {
    Worktrees,
    Caches,
    Docker,
    /// The user's own folders: dev tool, app and IDE caches, Trash, `/tmp`.
    Home,
    /// What only the administrator can clean.
    System,
}

impl Phase {
    /// The phases the scan reports steps for, in order; the scan test
    /// fails on a step from any other. The system groups' few quick steps
    /// show a busy bar instead.
    pub(crate) const STEPPED: &[Self] = &[Self::Worktrees, Self::Caches, Self::Docker, Self::Home];
}

/// How far the scan is: `done` of `total` items in `phase`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Step {
    pub(crate) done: usize,
    pub(crate) phase: Phase,
    pub(crate) total: usize,
}

#[derive(Debug)]
pub(crate) struct Report {
    pub(crate) caches: Caches,
    pub(crate) docker: Docker,
    pub(crate) home: Home,
    pub(crate) system: System,
    pub(crate) worktrees: Worktrees,
}

pub(super) fn locate_args() -> [&'static str; 4] {
    [
        "rev-parse",
        "--path-format=absolute",
        "--git-common-dir",
        "--show-toplevel",
    ]
}

/// The Git directory and the checkout `directory` is in, from
/// [`locate_args`]'s two lines.
pub(super) fn parse_locate(stdout: &str) -> Option<(String, PathBuf)> {
    let mut lines = stdout
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty());
    let key = lines.next().filter(|key| Path::new(key).is_absolute())?;
    let top = lines.next().filter(|top| Path::new(top).is_absolute())?;
    Some((key.to_owned(), PathBuf::from(top)))
}

/// Scan every group. Blocking and minutes long: run it on a thread of its
/// own. Nothing it runs writes; its one write is the running containers'
/// activity samples in OFA's own state directory, saved unless cancelled,
/// whose failure is only logged. Only cancellation fails it. `cancelled`
/// is shared with every check, so setting it reaches one already running.
pub(crate) fn scan(
    input: &Input,
    now: DateTime<Utc>,
    cancelled: &AtomicBool,
    progress: impl FnMut(Step),
) -> Result<Report> {
    let stop = || cancelled.load(Ordering::Relaxed);
    scan_with(
        input,
        cancelled,
        progress,
        || {
            judged(
                docker::scan(now, &stop),
                &input.running,
                &running::Paths::live(),
                now,
                stop,
            )
        },
        |progress| system::scan(progress, &stop),
        |progress| {
            home::scan(now.into(), &stop, |done, total| {
                progress(Step {
                    done,
                    phase: Phase::Home,
                    total,
                });
            })
        },
        |roots, caches, progress| projects::scan(roots, caches, &stop, progress),
    )
}

/// The Docker group `found`, with its running units judged by `policy`
/// and their samples kept at `paths` when the daemon is this machine's;
/// nothing is saved once `cancelled`.
pub(super) fn judged(
    found: Result<Docker>,
    policy: &RunningPolicy,
    paths: &running::Paths,
    now: DateTime<Utc>,
    cancelled: impl Fn() -> bool,
) -> Result<Docker> {
    let mut found = found?;
    if let Docker::Local { items, .. } = &mut found {
        running::classify(items, policy, paths, now, cancelled);
    }
    Ok(found)
}

/// [`scan`] with `docker` as the Docker group's scan, `system` as the
/// system groups', `home` as the home groups', and `projects` as the walk
/// of the home folder for artifacts outside the Herdr checkouts, which also
/// marks the caches found in them busy.
pub(super) fn scan_with<P: FnMut(Step)>(
    input: &Input,
    flag: &AtomicBool,
    mut progress: P,
    docker: impl FnOnce() -> Result<Docker>,
    system: impl FnOnce(&mut P) -> Result<System>,
    home: impl FnOnce(&mut P) -> Home,
    projects: impl FnOnce(&[PathBuf], &mut Caches, &mut dyn FnMut(usize, usize)) -> Result<()>,
) -> Result<Report> {
    let cancelled = &|| flag.load(Ordering::Relaxed);
    let stop = || {
        if cancelled() {
            Err(Error::Cancelled)
        } else {
            Ok(())
        }
    };
    // A workspace without worktree metadata still sits in a repository;
    // its other worktrees are found through that repository too.
    let mut repositories = input.repositories.clone();
    let mut roots = Vec::new();
    for directory in &input.directories {
        stop()?;
        let Some(directory) = directory.to_str() else {
            continue;
        };
        let Some((key, top)) = git_ok(directory, &locate_args(), "find the checkout")
            .ok()
            .and_then(|stdout| parse_locate(&String::from_utf8_lossy(&stdout)))
        else {
            continue;
        };
        roots.push(top);
        if !repositories.iter().any(|repo| repo.key == key) {
            repositories.push(Repository {
                branches: Vec::new(),
                key,
            });
        }
    }
    let worktrees = scan_worktrees(input, &repositories, &mut roots, flag, &mut progress)?;
    let roots = distinct(roots);
    let mut caches = Caches::default();
    let home_folder = caches::home_dir();
    for (done, root) in roots.iter().enumerate() {
        progress(Step {
            done,
            phase: Phase::Caches,
            total: roots.len(),
        });
        match caches::scan_root(
            root,
            home_folder.as_deref(),
            Instant::now() + ROOT_DEADLINE,
            cancelled,
        ) {
            Ok(scanned) => {
                caches.found.extend(scanned.caches);
                if scanned.incomplete {
                    caches.incomplete.push(root.clone());
                }
            }
            Err(Error::Cancelled) => return Err(Error::Cancelled),
            Err(error) => caches.failed.push((root.clone(), error)),
        }
    }
    stop()?;
    // The walk's steps follow the checkouts' in the same phase.
    let herdr = roots.len();
    projects(&roots, &mut caches, &mut |done: usize, total: usize| {
        progress(Step {
            done: herdr + done,
            phase: Phase::Caches,
            total: herdr + total,
        });
    })?;
    stop()?;
    progress(Step {
        done: 0,
        phase: Phase::Docker,
        total: 1,
    });
    let docker = docker()?;
    stop()?;
    let home = home(&mut progress);
    stop()?;
    let system = system(&mut progress)?;
    Ok(Report {
        caches,
        docker,
        home,
        system,
        worktrees,
    })
}

/// The worktree group, and every checkout its repositories have.
fn scan_worktrees(
    input: &Input,
    repositories: &[Repository],
    roots: &mut Vec<PathBuf>,
    flag: &AtomicBool,
    progress: &mut impl FnMut(Step),
) -> Result<Worktrees> {
    let cancelled = &|| flag.load(Ordering::Relaxed);
    let total = input.jobs.len() + repositories.len();
    let mut worktrees = Worktrees {
        workspaces: input.no_pr_data.clone(),
        ..Worktrees::default()
    };
    let directories: Vec<&Path> = input.directories.iter().map(PathBuf::as_path).collect();
    for (done, job) in input.jobs.iter().enumerate() {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        progress(Step {
            done,
            phase: Phase::Worktrees,
            total,
        });
        worktrees.workspaces.push(worktrees::check(job, flag));
    }
    for (index, repo) in repositories.iter().enumerate() {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        progress(Step {
            done: input.jobs.len() + index,
            phase: Phase::Worktrees,
            total,
        });
        let listed = match worktrees::list(&repo.key) {
            Ok(listed) => listed,
            Err(error) => {
                worktrees.failed.push((repo.key.clone(), error));
                continue;
            }
        };
        roots.extend(
            listed
                .iter()
                .filter(|entry| !entry.bare && entry.prunable.is_none())
                .map(|entry| PathBuf::from(&entry.path)),
        );
        let branches: Vec<&str> = repo.branches.iter().map(String::as_str).collect();
        for entry in worktrees::unmanaged(&listed, &branches, &directories) {
            worktrees
                .unmanaged
                .push(worktrees::describe(&repo.key, entry, cancelled));
        }
        match worktrees::prune_preview(&repo.key) {
            Ok(prune) if !prune.entries.is_empty() => worktrees.prune.push(prune),
            Ok(_) => {}
            Err(error) => worktrees.failed.push((repo.key.clone(), error)),
        }
    }
    Ok(worktrees)
}

/// `roots` without repeats, compared as the paths they resolve to; a root
/// that no longer resolves is kept once, and its scan reports why.
pub(super) fn distinct(roots: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut seen: Vec<PathBuf> = Vec::new();
    let mut kept = Vec::new();
    for root in roots {
        let resolved = std::fs::canonicalize(&root).unwrap_or_else(|_| root.clone());
        if !seen.contains(&resolved) {
            seen.push(resolved);
            kept.push(root);
        }
    }
    kept
}
