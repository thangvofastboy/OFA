//! Project build artifacts anywhere under the home folder, not only in the
//! checkouts Herdr knows. Linux only: elsewhere the walk finds nothing, as
//! the home groups do. The walk itself lives in `walk`.
//!
//! An artifact in a repository is offered only when Git ignores it and
//! tracks nothing in it, as in a Herdr checkout. One outside any repository
//! needs a kind that may be trusted on its marker alone. Every one starts
//! unticked, and one whose project a program works in is marked busy.

#[cfg(all(test, target_os = "linux"))]
mod tests;
#[cfg(target_os = "linux")]
mod walk;

use super::caches::Caches;
use std::path::PathBuf;

#[cfg(target_os = "linux")]
use {
    super::{
        Error as ScanError, Kind, Result,
        caches::{self, Cache, GIT_BATCH},
        home::{
            Dirs,
            procs::{Process, processes},
        },
    },
    std::{
        collections::BTreeMap,
        ffi::OsStr,
        fs,
        path::Path,
        time::{Duration, Instant},
    },
    walk::Limits,
};

/// How long the walk, its Git checks and its sizing may take together.
#[cfg(target_os = "linux")]
const HOME_DEADLINE: Duration = Duration::from_secs(120);
/// The deepest folder the walk enters, counted from the home folder.
#[cfg(target_os = "linux")]
const MAX_DEPTH: usize = 12;
/// The most folders the walk reads.
#[cfg(target_os = "linux")]
const MAX_DIRECTORIES: usize = 300_000;
/// The most artifacts the walk records.
#[cfg(target_os = "linux")]
const MAX_FOUND: usize = 4_096;
/// Folders in the home folder whose own tools fill them, never walked.
#[cfg(target_os = "linux")]
const SKIP_HOME: &[&str] = &[
    // keep-sorted start
    ".var", "Android", "go", "snap",
    // keep-sorted end
];

#[derive(Debug, thiserror::Error)]
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only Linux walks the home folder")
)]
pub enum Error {
    // keep-sorted start
    /// `statfs` failed on the home folder, so whether it is on a network
    /// file system is unknown.
    #[error("could not tell the home folder's file system, so it is not searched")]
    FileSystem(#[source] std::io::Error),
    /// The home folder is on NFS, SMB, CIFS or FUSE, where a walk could
    /// hang or cost the server dearly.
    #[error("the home folder is on a network file system, so it is not searched")]
    NetworkHome,
    // keep-sorted end
}

/// Marks the caches already found in `herdr_roots` busy when a program
/// works in their checkout, then adds the artifacts the walk of the home
/// folder finds outside those roots. Only cancellation fails it; any other
/// problem is a note in `caches`. `progress` hears `(done, total)` before
/// each of the home folder's own folders.
#[cfg(target_os = "linux")]
pub(super) fn scan(
    herdr_roots: &[PathBuf],
    caches: &mut Caches,
    cancelled: &impl Fn() -> bool,
    mut progress: impl FnMut(usize, usize),
) -> Result<()> {
    // Without an absolute `HOME` the home groups already say so.
    let Ok(dirs) = Dirs::from_env(|name| std::env::var_os(name)) else {
        return Ok(());
    };
    let processes = processes(&dirs.proc, cancelled);
    if cancelled() {
        return Err(ScanError::Cancelled);
    }
    for cache in &mut caches.found {
        cache.busy = busy(&processes, &cache.root);
    }
    let home = match fs::canonicalize(&dirs.home) {
        Ok(home) => home,
        Err(source) => {
            let path = dirs.home.clone();
            caches
                .failed
                .push((dirs.home, ScanError::Read { path, source }));
            return Ok(());
        }
    };
    match walk::network_home(&home) {
        Ok(false) => {}
        Ok(true) => {
            caches.failed.push((home, Error::NetworkHome.into()));
            return Ok(());
        }
        Err(source) => {
            caches.failed.push((home, Error::FileSystem(source).into()));
            return Ok(());
        }
    }
    let gopath = std::env::var_os("GOPATH");
    let mut skip = skip_top(&dirs, &home, gopath.as_deref());
    // A checkout at the home folder or above offers nothing itself (see
    // `caches::scan_root`), so the walk still looks inside it.
    skip.extend(
        herdr_roots
            .iter()
            .filter_map(|root| fs::canonicalize(root).ok())
            .filter(|root| !home.starts_with(root)),
    );
    let limits = Limits {
        deadline: Instant::now() + HOME_DEADLINE,
        depth: MAX_DEPTH,
        directories: MAX_DIRECTORIES,
        found: MAX_FOUND,
    };
    walk_home(
        &home,
        &skip,
        limits,
        &processes,
        caches,
        cancelled,
        &mut progress,
    )
}

/// Only Linux walks the home folder.
#[cfg(not(target_os = "linux"))]
pub(super) fn scan(
    _herdr_roots: &[PathBuf],
    _caches: &mut Caches,
    _cancelled: &impl Fn() -> bool,
    _progress: impl FnMut(usize, usize),
) -> super::Result<()> {
    Ok(())
}

/// The canonical folders the walk never enters: every group root of the
/// home groups and the tool folders, but never `home` itself.
#[cfg(target_os = "linux")]
fn skip_top(dirs: &Dirs, home: &Path, gopath: Option<&OsStr>) -> Vec<PathBuf> {
    dirs.protected()
        .into_iter()
        .map(Path::to_path_buf)
        .chain(SKIP_HOME.iter().map(|name| dirs.home.join(name)))
        .chain(gopath.into_iter().flat_map(std::env::split_paths))
        .filter_map(|path| fs::canonicalize(path).ok())
        .filter(|path| path != home)
        .collect()
}

/// Whether a program works in `project` or below it.
#[cfg(target_os = "linux")]
fn busy(processes: &[Process], project: &Path) -> bool {
    processes.iter().any(|process| {
        process
            .cwd
            .as_deref()
            .is_some_and(|cwd| cwd.starts_with(project))
    })
}

/// Walks the canonical `home`, skipping `skip`, and adds what may be
/// offered to `caches`.
#[cfg(target_os = "linux")]
fn walk_home(
    home: &Path,
    skip: &[PathBuf],
    limits: Limits,
    processes: &[Process],
    caches: &mut Caches,
    cancelled: &impl Fn() -> bool,
    progress: &mut impl FnMut(usize, usize),
) -> Result<()> {
    let walked = match walk::walk(home, skip, limits, cancelled, progress) {
        Ok(walked) => walked,
        Err(ScanError::Cancelled) => return Err(ScanError::Cancelled),
        Err(error) => {
            caches.failed.push((home.to_path_buf(), error));
            return Ok(());
        }
    };
    let mut incomplete = walked.incomplete;
    // Grouped by the repository each is in, or none.
    let mut groups: BTreeMap<Option<PathBuf>, Vec<(PathBuf, Kind)>> = BTreeMap::new();
    for (path, kind) in walked.found {
        if caches.found.iter().any(|cache| cache.path == path) {
            continue;
        }
        groups
            .entry(caches::repo_top(&path, Some(home)))
            .or_default()
            .push((path, kind));
    }
    for (top, candidates) in groups {
        let allowed = match &top {
            None => candidates
                .into_iter()
                .filter(|(_, kind)| kind.outside_repo())
                .collect(),
            Some(top) => match in_repo(top, &candidates, limits.deadline, cancelled) {
                Ok((allowed, cut)) => {
                    incomplete |= cut;
                    allowed
                }
                Err(ScanError::Cancelled) => return Err(ScanError::Cancelled),
                Err(error) => {
                    caches.failed.push((top.clone(), error));
                    continue;
                }
            },
        };
        for (path, kind) in allowed {
            if cancelled() {
                return Err(ScanError::Cancelled);
            }
            if Instant::now() >= limits.deadline {
                incomplete = true;
            }
            // Outside a repository the project is the marker's folder.
            let Some(root) = top.clone().or_else(|| path.parent().map(Path::to_path_buf)) else {
                continue;
            };
            let in_use = busy(processes, &root);
            let size = caches::size(&path, limits.deadline, cancelled);
            caches.found.push(Cache {
                busy: in_use,
                kind,
                outside_repo: top.is_none(),
                path,
                root,
                size,
                walked: true,
            });
        }
    }
    if cancelled() {
        return Err(ScanError::Cancelled);
    }
    if incomplete {
        caches.incomplete.push(home.to_path_buf());
    }
    Ok(())
}

/// Which of `candidates` the repository at `top` ignores and tracks
/// nothing in, asked in batches, and whether the deadline cut it short.
#[cfg(target_os = "linux")]
fn in_repo(
    top: &Path,
    candidates: &[(PathBuf, Kind)],
    deadline: Instant,
    cancelled: &impl Fn() -> bool,
) -> Result<(Vec<(PathBuf, Kind)>, bool)> {
    // Git is given text; a path that is not UTF-8 is left out.
    let relatives: Vec<(&str, &PathBuf, Kind)> = candidates
        .iter()
        .filter_map(|(path, kind)| Some((path.strip_prefix(top).ok()?.to_str()?, path, *kind)))
        .collect();
    let mut allowed = Vec::new();
    for chunk in relatives.chunks(GIT_BATCH) {
        if cancelled() {
            return Err(ScanError::Cancelled);
        }
        if Instant::now() >= deadline {
            return Ok((allowed, true));
        }
        let names: Vec<&str> = chunk.iter().map(|(relative, _, _)| *relative).collect();
        let ok = caches::repo_allows(top, &names)?;
        allowed.extend(
            chunk
                .iter()
                .filter(|(relative, _, _)| ok.contains(relative))
                .map(|(_, path, kind)| ((*path).clone(), *kind)),
        );
    }
    Ok((allowed, false))
}
