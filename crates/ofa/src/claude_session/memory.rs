//! The memory files and skills a session starts with, sized to estimate their
//! share of its context. Memory files are measured by their size alone and
//! never opened; a skill counts by its front matter (name and description,
//! which is what Claude Code lists up front), read within the Extensions
//! page's bounds. Tokens are estimated as bytes / 4.
use std::{
    collections::HashSet,
    path::{Path, PathBuf},
};

/// The most memory files counted.
const MAX_MEMORY_FILES: usize = 32;
/// The most folders walked up from the cwd.
const MAX_DEPTH: usize = 32;
/// The most `.md` files of one `rules` folder looked at.
const MAX_RULES: usize = 64;
const BYTES_PER_TOKEN: u64 = 4;

/// A file and its estimated tokens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SizedFile {
    pub(crate) path: PathBuf,
    pub(crate) tokens: u64,
}

/// The checkout `cwd` is in: the nearest folder holding `.git`, a folder in
/// a clone and a file in a linked worktree.
pub(crate) fn repo_root(cwd: &Path) -> Option<PathBuf> {
    cwd.ancestors()
        .take(MAX_DEPTH)
        .find(|dir| dir.join(".git").exists())
        .map(Path::to_owned)
}

/// The memory files Claude Code loads for a session in `cwd` under the
/// config folder `config`, with sizes, in this order:
/// - `<config>/CLAUDE.md` and `<config>/rules/*.md`;
/// - the project's auto memory index in `project`, the transcript's folder;
/// - in `cwd` and each folder above it up to `/`: `CLAUDE.md`,
///   `CLAUDE.local.md`, `.claude/CLAUDE.md` and `.claude/rules/*.md`.
///
/// Files that do not exist are left out, one reached twice through symlinks
/// counts once, and at most [`MAX_MEMORY_FILES`] are taken. Only the top
/// level of a `rules` folder is looked at, at most [`MAX_RULES`] `.md` files.
pub(crate) fn memory_files(config: &Path, cwd: &Path, project: Option<&Path>) -> Vec<SizedFile> {
    let mut candidates = vec![config.join("CLAUDE.md")];
    candidates.extend(rules(&config.join("rules")));
    if let Some(project) = project {
        candidates.push(project.join("memory").join("MEMORY.md"));
    }
    for dir in cwd.ancestors().take(MAX_DEPTH) {
        candidates.push(dir.join("CLAUDE.md"));
        candidates.push(dir.join("CLAUDE.local.md"));
        candidates.push(dir.join(".claude").join("CLAUDE.md"));
        candidates.extend(rules(&dir.join(".claude").join("rules")));
    }
    let mut seen = HashSet::new();
    candidates
        .into_iter()
        .filter_map(|path| {
            let meta = std::fs::metadata(&path)
                .ok()
                .filter(|meta| meta.is_file())?;
            let key = path.canonicalize().unwrap_or_else(|_| path.clone());
            seen.insert(key).then_some(SizedFile {
                tokens: meta.len() / BYTES_PER_TOKEN,
                path,
            })
        })
        .take(MAX_MEMORY_FILES)
        .collect()
}

/// The `.md` files in a `rules` folder, by name.
fn rules(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
        .take(MAX_RULES)
        .collect();
    found.sort();
    found
}

/// The skills under each of `roots` (`<config>/skills`, `<repo>/.claude/skills`),
/// each with its front matter's estimated tokens. A folder reached twice
/// through symlinks counts once.
pub(crate) fn skills(roots: &[PathBuf]) -> Vec<(String, u64)> {
    let mut seen = HashSet::new();
    roots
        .iter()
        .filter(|root| seen.insert(root.canonicalize().unwrap_or_else(|_| root.to_path_buf())))
        .flat_map(|root| crate::extensions::skills_in(root))
        .map(|entry| {
            let bytes = (entry.name.len() + entry.description.len()) as u64;
            (entry.name, bytes / BYTES_PER_TOKEN)
        })
        .collect()
}
