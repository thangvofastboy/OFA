//! Skills and agents are files: a directory per skill with a `SKILL.md`, and
//! one `.md` per agent. Only the front matter is read, and only a bounded
//! amount of each file.

use super::Entry;
use std::{
    fs,
    path::{Path, PathBuf},
};

const MAX_FILE: u64 = 64 * 1024;
const MAX_ENTRIES: usize = 500;

/// The user's skills, from `~/.claude/skills`.
pub(super) fn skills() -> Vec<Entry> {
    claude_dir("skills").map_or_else(Vec::new, |root| skills_in(&root))
}

/// The skills in `root`, one folder each with a `SKILL.md`, by name.
pub(crate) fn skills_in(root: &Path) -> Vec<Entry> {
    sorted_dirs(root)
        .iter()
        .filter_map(|dir| front_matter(&dir.join("SKILL.md")))
        .collect()
}

/// The user's agents, from `~/.claude/agents`.
pub(super) fn agents() -> Vec<Entry> {
    let Some(root) = claude_dir("agents") else {
        return Vec::new();
    };
    let mut paths: Vec<PathBuf> = fs::read_dir(&root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
        .collect();
    paths.sort();
    paths.truncate(MAX_ENTRIES);
    paths.iter().filter_map(|path| front_matter(path)).collect()
}

fn claude_dir(name: &str) -> Option<PathBuf> {
    let home = std::env::var_os("HOME").map(PathBuf::from)?;
    Some(home.join(".claude").join(name))
}

fn sorted_dirs(root: &Path) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();
    dirs.sort();
    dirs.truncate(MAX_ENTRIES);
    dirs
}

/// `name` and `description` from the `---` block at the top of `path`.
fn front_matter(path: &Path) -> Option<Entry> {
    use std::io::Read;
    let file = fs::File::open(path).ok()?;
    let mut text = String::new();
    file.take(MAX_FILE).read_to_string(&mut text).ok()?;
    super::parse::front_matter(&text)
}
