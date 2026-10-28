//! What each project leaves out of search: folders and file patterns the
//! user excluded, as an IDE marks a folder excluded. Go to File, Go to
//! Symbol and Find in Files all skip them; Git's own ignores already leave
//! out what the project ignores. Kept per project folder in OFA's state, so
//! nothing is written into the checkout, and saved on a worker.
use crate::state_file;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

const FILE: &str = "search-exclusions.json";
const MAX_FILE_BYTES: u64 = 1 << 20;
/// Patterns kept for one project, and projects kept.
const MAX_PATTERNS: usize = 200;
const MAX_PROJECTS: usize = 500;
const MAX_PATTERN_CHARS: usize = 300;

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    projects: BTreeMap<String, Vec<String>>,
}

/// One excluded path or pattern, relative to the project, with `/`
/// separators. A pattern holding `*` or `?` is a glob, matched against the
/// whole path when it holds `/` and against the file name otherwise; any
/// other is a folder or file, excluded with everything under it.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Pattern {
    Path(String),
    Glob { pattern: String, whole: bool },
}

impl Pattern {
    fn parse(text: &str) -> Option<Self> {
        let text = text.trim().trim_start_matches("./").trim_matches('/');
        if text.is_empty() || text.chars().count() > MAX_PATTERN_CHARS {
            return None;
        }
        Some(match text.contains(['*', '?']) {
            true => Self::Glob {
                pattern: text.to_owned(),
                whole: text.contains('/'),
            },
            false => Self::Path(text.to_owned()),
        })
    }

    fn matches(&self, path: &str) -> bool {
        match self {
            Self::Path(prefix) => {
                path == prefix
                    || path
                        .strip_prefix(prefix.as_str())
                        .is_some_and(|rest| rest.starts_with('/'))
            }
            Self::Glob { pattern, whole } => {
                let subject = match whole {
                    true => path,
                    false => path.rsplit('/').next().unwrap_or(path),
                };
                glob(pattern.as_bytes(), subject.as_bytes())
            }
        }
    }
}

/// Whether `text` matches `pattern`, where `*` is any run and `?` any one
/// byte. Iterative, so a long pattern cannot recurse deeply.
fn glob(pattern: &[u8], text: &[u8]) -> bool {
    let (mut p, mut t) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        match pattern.get(p) {
            Some(b'*') => {
                star = Some((p, t));
                p += 1;
            }
            Some(&c) if c == b'?' || c == text[t] => {
                p += 1;
                t += 1;
            }
            _ => match star {
                Some((at, from)) => {
                    p = at + 1;
                    t = from + 1;
                    star = Some((at, from + 1));
                }
                None => return false,
            },
        }
    }
    pattern[p..].iter().all(|c| *c == b'*')
}

/// A project's exclusions, owned, for a search on another thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Matcher {
    patterns: Vec<Pattern>,
}

impl Matcher {
    pub(crate) fn new<'a>(patterns: impl IntoIterator<Item = &'a str>) -> Self {
        Self {
            patterns: patterns.into_iter().filter_map(Pattern::parse).collect(),
        }
    }

    /// Whether `path`, relative to the project, is left out.
    pub(crate) fn excludes(&self, path: &str) -> bool {
        self.patterns.iter().any(|pattern| pattern.matches(path))
    }
}

/// Every project's exclusions, as the app keeps them.
#[derive(Default)]
pub(crate) struct Exclusions {
    projects: BTreeMap<String, Vec<String>>,
    writer: Option<state_file::Writer<Saved>>,
}

impl gpui::Global for Exclusions {}

fn key(root: &Path) -> String {
    root.to_string_lossy().into_owned()
}

impl Exclusions {
    fn path() -> Option<PathBuf> {
        crate::preferences::state_dir().map(|dir| dir.join(FILE))
    }

    /// Called before starting GPUI. A missing or damaged file excludes
    /// nothing.
    pub(crate) fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        let projects = state_file::read(&path, MAX_FILE_BYTES)
            .ok()
            .flatten()
            .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok())
            .map(|saved| saved.projects)
            .unwrap_or_default();
        let writer = state_file::Writer::start("search-exclusions", path)
            .inspect_err(
                |error| tracing::warn!(%error, "Cannot start the search exclusions worker"),
            )
            .ok();
        Self { projects, writer }
    }

    /// The project's exclusions as last saved, read from disk, for a
    /// command run outside the app. Blocking.
    pub(crate) fn read_matcher(root: &Path) -> Matcher {
        let saved = Self::path()
            .and_then(|path| state_file::read(&path, MAX_FILE_BYTES).ok().flatten())
            .and_then(|bytes| serde_json::from_slice::<Saved>(&bytes).ok())
            .unwrap_or_default();
        let patterns = saved.projects.get(&key(root)).cloned().unwrap_or_default();
        Matcher::new(patterns.iter().map(String::as_str))
    }

    pub(crate) fn install(self, cx: &mut gpui::App) {
        cx.set_global(self);
    }

    /// The exclusions of the project at `root`, as typed.
    pub(crate) fn patterns(cx: &gpui::App, root: &Path) -> Vec<String> {
        cx.try_global::<Self>()
            .and_then(|this| this.projects.get(&key(root)).cloned())
            .unwrap_or_default()
    }

    pub(crate) fn matcher(cx: &gpui::App, root: &Path) -> Matcher {
        let patterns = Self::patterns(cx, root);
        Matcher::new(patterns.iter().map(String::as_str))
    }

    /// Excludes `pattern` from the project at `root`, or includes it again
    /// when it was excluded. Whether it is excluded now.
    pub(crate) fn toggle(cx: &mut gpui::App, root: &Path, pattern: &str) -> bool {
        let Some(parsed) = Pattern::parse(pattern) else {
            return false;
        };
        let text = match &parsed {
            Pattern::Path(text) | Pattern::Glob { pattern: text, .. } => text.clone(),
        };
        if !cx.has_global::<Self>() {
            cx.set_global(Self::default());
        }
        let this = cx.global_mut::<Self>();
        let entry = this.projects.entry(key(root)).or_default();
        let excluded = match entry.iter().position(|kept| *kept == text) {
            Some(at) => {
                entry.remove(at);
                false
            }
            None if entry.len() < MAX_PATTERNS => {
                entry.push(text);
                true
            }
            None => false,
        };
        this.projects.retain(|_, patterns| !patterns.is_empty());
        while this.projects.len() > MAX_PROJECTS {
            this.projects.pop_first();
        }
        if let Some(writer) = &this.writer {
            writer.save(Saved {
                projects: this.projects.clone(),
            });
        }
        excluded
    }
}

#[cfg(test)]
mod tests;
