//! Which run a transcript's spend belongs to. An agent's working directory is
//! the checkout it was started in, so a directory inside a dispatched run's
//! worktree is that run's; any other is unattributed, and counted for the
//! repository it lies in when there is one.
use crate::{ledger::Worktree, orchestrator::Repository};
use std::{
    collections::HashMap,
    fs,
    io::Read,
    path::{Path, PathBuf},
};
use uuid::Uuid;

/// Working directories whose repository is remembered between ticks.
const MAX_CACHED: usize = 4096;
/// The largest `.git` or `commondir` file read; real ones are one line.
const MAX_POINTER_BYTES: u64 = 4096;

/// The run whose worktree holds `cwd`: the deepest, when worktrees nest.
pub(crate) fn run_for<'a>(cwd: &str, worktrees: &'a [Worktree]) -> Option<&'a Worktree> {
    let cwd = Path::new(cwd);
    worktrees
        .iter()
        .filter(|worktree| !worktree.path.is_empty() && cwd.starts_with(&worktree.path))
        .max_by_key(|worktree| Path::new(&worktree.path).components().count())
}

/// Repositories of working directories, as the orchestrator keys them,
/// looked up on disk once each.
#[derive(Debug, Default)]
pub(crate) struct Repositories {
    known: HashMap<String, Option<Uuid>>,
}

impl Repositories {
    pub(crate) fn of(&mut self, cwd: &str) -> Option<Uuid> {
        if let Some(known) = self.known.get(cwd) {
            return *known;
        }
        if self.known.len() >= MAX_CACHED {
            self.known.clear();
        }
        let repo = common_dir(Path::new(cwd)).map(|common| Repository::Local(common).id());
        self.known.insert(cwd.to_owned(), repo);
        repo
    }
}

/// The Git common directory of the checkout holding `dir`, canonical as
/// `git rev-parse --git-common-dir` reports it, found without running Git.
pub(crate) fn common_dir(dir: &Path) -> Option<PathBuf> {
    for folder in dir.ancestors() {
        let dot_git = folder.join(".git");
        let Ok(metadata) = fs::symlink_metadata(&dot_git) else {
            continue;
        };
        let common = if metadata.is_dir() {
            dot_git
        } else if metadata.is_file() {
            // A linked worktree: `.git` points at its own Git directory,
            // whose `commondir` names the shared one.
            let git_dir = folder.join(small(&dot_git)?.strip_prefix("gitdir:")?.trim());
            match small(&git_dir.join("commondir")) {
                Some(common) => git_dir.join(common.trim()),
                None => git_dir,
            }
        } else {
            return None;
        };
        return fs::canonicalize(common).ok();
    }
    None
}

fn small(path: &Path) -> Option<String> {
    let mut text = String::new();
    fs::File::open(path)
        .ok()?
        .take(MAX_POINTER_BYTES)
        .read_to_string(&mut text)
        .ok()?;
    Some(text)
}
