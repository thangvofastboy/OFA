//! Rebuildable build caches inside the checkouts Herdr knows. A directory is
//! offered only when its name and its kind's marker agree, Git ignores it,
//! and Git tracks nothing inside it. The walk never follows a symbolic link,
//! never leaves its root, and stops at `.git`, `node_modules`, and nested
//! repositories.

use super::{Error, Kind, REBUILDABLE, Result, git_input};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

/// The most directories one Git command is asked about.
const GIT_BATCH: usize = 256;
/// The deepest directory the walk looks in, counted from the root.
const MAX_DEPTH: usize = 8;
/// The most directories one root's walk reads.
const MAX_DIRECTORIES: usize = 50_000;
/// The most entries one directory's size adds up before it is reported as a
/// lower bound.
const MAX_SIZE_ENTRIES: usize = 2_000_000;

/// How big a directory is. Adding up stops at the deadline or the entry
/// budget, and an unreadable entry cannot be counted; either way the size is
/// only a lower bound, never a made-up zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CacheSize {
    AtLeast(u64),
    Exact(u64),
}

impl CacheSize {
    pub(crate) fn bytes(self) -> u64 {
        match self {
            Self::AtLeast(bytes) | Self::Exact(bytes) => bytes,
        }
    }
}

/// One rebuildable directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Cache {
    pub(crate) kind: Kind,
    pub(crate) path: PathBuf,
    /// The checkout it was found in.
    pub(crate) root: PathBuf,
    pub(crate) size: CacheSize,
}

/// The caches of every checkout, and the checkouts that could not be read.
#[derive(Debug, Default)]
pub(crate) struct Caches {
    pub(crate) failed: Vec<(PathBuf, Error)>,
    pub(crate) found: Vec<Cache>,
    /// Checkouts whose scan stopped at its deadline or directory budget, so
    /// more caches may be there than were found.
    pub(crate) incomplete: Vec<PathBuf>,
}

/// One checkout's caches, and whether its scan ran to the end.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct RootScan {
    pub(super) caches: Vec<Cache>,
    pub(super) incomplete: bool,
}

/// What [`find`] walked.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Walk {
    pub(super) found: Vec<(PathBuf, Kind)>,
    /// The deadline or the directory budget stopped the walk.
    pub(super) incomplete: bool,
}

/// The kind `name` is in `parent`, when its marker is there too.
pub(super) fn kind_of(parent: &Path, name: &str) -> Option<Kind> {
    let kind = REBUILDABLE
        .iter()
        .find(|(known, _)| *known == name)
        .and_then(|(_, kind)| *kind)?;
    let dir = parent.join(name);
    let file = |path: PathBuf| fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file());
    let any = |names: &[&str]| names.iter().any(|name| file(parent.join(name)));
    let marked = match kind {
        Kind::Cargo => {
            file(parent.join("Cargo.toml"))
                && (file(dir.join("CACHEDIR.TAG")) || file(dir.join(".rustc_info.json")))
        }
        Kind::Gradle => any(&["settings.gradle", "settings.gradle.kts"]),
        Kind::GradleBuild => any(&["build.gradle", "build.gradle.kts"]),
        Kind::Node => file(parent.join("package.json")),
        Kind::Python => true,
    };
    marked.then_some(kind)
}

/// The directories under `root` whose name and marker make them a cache.
/// `root` must be canonical; every path found is under it, since the walk
/// joins only names it read and never steps through a link.
pub(super) fn find(root: &Path, deadline: Instant, cancelled: &impl Fn() -> bool) -> Result<Walk> {
    find_within(root, deadline, MAX_DIRECTORIES, cancelled)
}

/// [`find`] reading at most `budget` directories.
pub(super) fn find_within(
    root: &Path,
    deadline: Instant,
    budget: usize,
    cancelled: &impl Fn() -> bool,
) -> Result<Walk> {
    let mut found = Vec::new();
    let mut incomplete = false;
    let mut stack = vec![(root.to_path_buf(), 0)];
    let mut read = 0;
    while let Some((dir, depth)) = stack.pop() {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        if read == budget || Instant::now() >= deadline {
            incomplete = true;
            break;
        }
        read += 1;
        let entries = match fs::read_dir(&dir) {
            Ok(entries) => entries,
            Err(source) if depth == 0 => return Err(Error::Read { path: dir, source }),
            // A directory below the root the user cannot read holds
            // nothing this scan could offer.
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            // `DirEntry::file_type` does not follow links, so a linked
            // directory is neither offered nor entered.
            if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                continue;
            }
            let name = entry.file_name();
            let Some(name) = name.to_str() else {
                continue;
            };
            let path = dir.join(name);
            if let Some(kind) = kind_of(&dir, name) {
                found.push((path, kind));
                continue;
            }
            let nested = fs::symlink_metadata(path.join(".git")).is_ok();
            if name == ".git" || name == "node_modules" || nested || depth + 1 > MAX_DEPTH {
                continue;
            }
            stack.push((path, depth + 1));
        }
    }
    found.retain(|(path, _)| path.starts_with(root) && path != root);
    found.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(Walk { found, incomplete })
}

/// Arguments asking Git which of the paths on its input it ignores.
pub(super) fn check_ignore_args() -> [&'static str; 3] {
    ["check-ignore", "-z", "--stdin"]
}

/// `relatives` as `git check-ignore -z --stdin` reads them.
pub(super) fn check_ignore_input(relatives: &[&str]) -> String {
    relatives.iter().flat_map(|path| [*path, "\0"]).collect()
}

/// The paths `git check-ignore -z` printed. It exits 0 when it printed
/// some, 1 when it ignores none, and 128 on an error, which is refused.
pub(super) fn parse_ignored(code: Option<i32>, stdout: &[u8]) -> Result<Vec<String>> {
    match code {
        Some(0) => Ok(stdout
            .split(|byte| *byte == 0)
            .filter(|path| !path.is_empty())
            .filter_map(|path| std::str::from_utf8(path).ok())
            .map(str::to_owned)
            .collect()),
        Some(1) => Ok(Vec::new()),
        _ => Err(Error::Failed {
            program: "git",
            operation: "check ignored files",
            details: String::new(),
        }),
    }
}

/// Arguments listing what Git tracks under any of `relatives`.
pub(super) fn ls_files_args<'a>(relatives: &[&'a str]) -> Vec<&'a str> {
    let mut args = vec!["ls-files", "-z", "--"];
    args.extend_from_slice(relatives);
    args
}

/// Which of `relatives` hold no tracked file, by `git ls-files -z` output.
/// Output cut short may have hidden any of them, so then none is clear.
pub(super) fn untracked<'a>(relatives: &[&'a str], stdout: &[u8], truncated: bool) -> Vec<&'a str> {
    if truncated {
        return Vec::new();
    }
    let tracked: Vec<&[u8]> = stdout
        .split(|byte| *byte == 0)
        .filter(|path| !path.is_empty())
        .collect();
    relatives
        .iter()
        .copied()
        .filter(|dir| {
            !tracked.iter().any(|path| {
                path.strip_prefix(dir.as_bytes())
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(b"/"))
            })
        })
        .collect()
}

/// Which of `relatives` Git ignores and tracks nothing in: one
/// `check-ignore` and one `ls-files` for them all. Any doubt keeps a
/// directory out.
pub(super) fn git_allows<'a>(root: &str, relatives: &[&'a str]) -> Result<Vec<&'a str>> {
    // Git reads a path that starts with `:` as pathspec magic (`:(top)x` is
    // `x`), and `check-ignore` refuses `GIT_LITERAL_PATHSPECS`, so such a
    // folder is never offered. Other paths only widen what `ls-files`
    // matches, which keeps more out, never less.
    let relatives: Vec<&'a str> = relatives
        .iter()
        .copied()
        .filter(|relative| !relative.starts_with(':'))
        .collect();
    if relatives.is_empty() {
        return Ok(Vec::new());
    }
    let output = git_input(
        root,
        &check_ignore_args(),
        &check_ignore_input(&relatives),
        "check ignored files",
    )?;
    if output.truncated {
        return Ok(Vec::new());
    }
    let ignored =
        parse_ignored(output.status.code(), &output.stdout).map_err(|_| Error::Failed {
            program: "git",
            operation: "check ignored files",
            details: crate::process::complaint(&output.stderr),
        })?;
    let ignored: Vec<&'a str> = relatives
        .iter()
        .copied()
        .filter(|dir| ignored.iter().any(|path| path == dir))
        .collect();
    if ignored.is_empty() {
        return Ok(Vec::new());
    }
    let output = git_input(root, &ls_files_args(&ignored), "", "list tracked files")?;
    if !output.status.success() {
        return Err(Error::Failed {
            program: "git",
            operation: "list tracked files",
            details: crate::process::complaint(&output.stderr),
        });
    }
    Ok(untracked(&ignored, &output.stdout, output.truncated))
}

/// How much `dir` holds on disk, adding up until `deadline`. Links are
/// counted as themselves, never followed.
pub(super) fn size(dir: &Path, deadline: Instant, cancelled: &impl Fn() -> bool) -> CacheSize {
    let mut total = 0u64;
    let mut seen = 0;
    let mut stack = vec![dir.to_path_buf()];
    let mut complete = true;
    while let Some(dir) = stack.pop() {
        if cancelled() || Instant::now() >= deadline || seen >= MAX_SIZE_ENTRIES {
            return CacheSize::AtLeast(total);
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            complete = false;
            continue;
        };
        for entry in entries {
            seen += 1;
            let Ok(entry) = entry else {
                complete = false;
                continue;
            };
            // `DirEntry::metadata` does not follow links.
            let Ok(meta) = entry.metadata() else {
                complete = false;
                continue;
            };
            total = total.saturating_add(disk_bytes(&meta));
            if meta.is_dir() {
                stack.push(entry.path());
            }
        }
    }
    if complete {
        CacheSize::Exact(total)
    } else {
        CacheSize::AtLeast(total)
    }
}

/// The space a file takes on disk, which for sparse or small files differs
/// from its length.
fn disk_bytes(meta: &fs::Metadata) -> u64 {
    #[cfg(unix)]
    {
        std::os::unix::fs::MetadataExt::blocks(meta).saturating_mul(512)
    }
    #[cfg(not(unix))]
    {
        meta.len()
    }
}

/// The caches in the checkout at `root`, with their sizes. Past
/// `deadline` nothing more is checked or sized, and the scan says it is
/// incomplete.
pub(super) fn scan_root(
    root: &Path,
    deadline: Instant,
    cancelled: &impl Fn() -> bool,
) -> Result<RootScan> {
    let root = fs::canonicalize(root).map_err(|source| Error::Read {
        path: root.to_path_buf(),
        source,
    })?;
    // Git is given text arguments; a checkout whose path is not UTF-8 is
    // left alone rather than named lossily.
    let Some(root_text) = root.to_str() else {
        return Ok(RootScan::default());
    };
    let walk = find(&root, deadline, cancelled)?;
    let mut scan = RootScan {
        caches: Vec::new(),
        incomplete: walk.incomplete,
    };
    let relatives: Vec<(&str, &PathBuf, Kind)> = walk
        .found
        .iter()
        .filter_map(|(path, kind)| {
            let relative = path.strip_prefix(&root).ok()?.to_str()?;
            Some((relative, path, *kind))
        })
        .collect();
    for chunk in relatives.chunks(GIT_BATCH) {
        if cancelled() {
            return Err(Error::Cancelled);
        }
        if Instant::now() >= deadline {
            scan.incomplete = true;
            break;
        }
        let names: Vec<&str> = chunk.iter().map(|(relative, _, _)| *relative).collect();
        let allowed = git_allows(root_text, &names)?;
        for (relative, path, kind) in chunk {
            if !allowed.contains(relative) {
                continue;
            }
            if Instant::now() >= deadline {
                scan.incomplete = true;
            }
            let size = size(path, deadline, cancelled);
            scan.caches.push(Cache {
                kind: *kind,
                path: (*path).clone(),
                root: root.clone(),
                size,
            });
        }
    }
    Ok(scan)
}
