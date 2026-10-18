//! A table of contents for a repository's Markdown, so an agent reads the
//! outline first (a few hundred tokens) and then only the section it needs,
//! instead of whole files. Nothing is indexed or stored; each call reads the
//! files, within fixed limits, and never leaves the repository folder.

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests;

use std::path::{Path, PathBuf};

const MAX_FILES: usize = 200;
const MAX_DEPTH: usize = 6;
const MAX_FILE: u64 = 512 * 1024;
/// What one section prints, in bytes.
pub(crate) const MAX_SECTION: usize = 16 * 1024;
const SKIPPED: [&str; 3] = ["target", "node_modules", "vendor"];

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("{} has no section named {title:?}", path.display())]
    NoSection { path: PathBuf, title: String },
    #[error("{} is not a Markdown file inside the repository", .0.display())]
    NotMarkdown(PathBuf),
    #[error("Cannot read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("{} is larger than {MAX_FILE} bytes", .0.display())]
    TooLarge(PathBuf),
    // keep-sorted end
}

pub(crate) type Result<T> = std::result::Result<T, Error>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Heading {
    pub(crate) level: usize,
    pub(crate) line: usize,
    pub(crate) title: String,
    /// A rough size of the section's own text: a quarter of its characters.
    pub(crate) tokens: usize,
}

/// The headings of `text`, ignoring `#` lines inside code fences.
pub(crate) fn headings(text: &str) -> Vec<Heading> {
    let mut found: Vec<(usize, usize, String, usize)> = Vec::new();
    let mut fenced = false;
    for (index, line) in text.lines().enumerate() {
        if line.trim_start().starts_with("```") || line.trim_start().starts_with("~~~") {
            fenced = !fenced;
        }
        if let Some((level, title)) = heading(line).filter(|_| !fenced) {
            found.push((level, index + 1, title, 0));
        }
        if let Some(last) = found.last_mut() {
            last.3 += line.len() + 1;
        }
    }
    found
        .into_iter()
        .map(|(level, line, title, chars)| Heading {
            level,
            line,
            title,
            tokens: chars.div_ceil(4),
        })
        .collect()
}

fn heading(line: &str) -> Option<(usize, String)> {
    let level = line.chars().take_while(|c| *c == '#').count();
    let title = line[level..]
        .strip_prefix(' ')?
        .trim()
        .trim_end_matches('#')
        .trim();
    ((1..=6).contains(&level) && !title.is_empty()).then(|| (level, title.to_owned()))
}

/// The section titled `title` (case-insensitive), from its heading to the
/// next one of the same or a higher level, cut at [`MAX_SECTION`] bytes.
pub(crate) fn section<'a>(text: &'a str, title: &str) -> Option<&'a str> {
    let all = headings(text);
    let at = all
        .iter()
        .position(|found| found.title.eq_ignore_ascii_case(title.trim()))?;
    let end_line = all[at + 1..]
        .iter()
        .find(|next| next.level <= all[at].level)
        .map(|next| next.line);
    let lines: Vec<&str> = text.lines().collect();
    let from = all[at].line - 1;
    let to = end_line.map_or(lines.len(), |line| line - 1);
    let start = lines[..from]
        .iter()
        .map(|line| line.len() + 1)
        .sum::<usize>();
    let len: usize = lines[from..to].iter().map(|line| line.len() + 1).sum();
    let mut stop = (start + len).min(text.len()).min(start + MAX_SECTION);
    while !text.is_char_boundary(stop) {
        stop -= 1;
    }
    Some(text[start..stop].trim_end())
}

/// The Markdown files under `root`, as paths relative to it, sorted. Hidden
/// folders and build folders are skipped. Blocking.
pub(crate) fn files(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    walk(root, root, 0, &mut found);
    found.sort();
    found
}

fn walk(root: &Path, dir: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if depth > MAX_DEPTH || found.len() >= MAX_FILES {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if name.starts_with('.') || kind.is_symlink() {
            continue;
        }
        let path = entry.path();
        if kind.is_dir() && !SKIPPED.contains(&name) {
            walk(root, &path, depth + 1, found);
        } else if kind.is_file()
            && name.ends_with(".md")
            && let Ok(relative) = path.strip_prefix(root)
            && found.len() < MAX_FILES
        {
            found.push(relative.to_path_buf());
        }
    }
}

/// `relative` read under `root`, refusing anything that is not a Markdown
/// file inside it. Blocking.
pub(crate) fn read(root: &Path, relative: &Path) -> Result<String> {
    let bad = || Error::NotMarkdown(relative.to_owned());
    if relative.is_absolute()
        || relative
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
        || relative.extension().is_none_or(|ext| ext != "md")
    {
        return Err(bad());
    }
    let path = root.join(relative);
    let inside = std::fs::canonicalize(&path)
        .ok()
        .zip(std::fs::canonicalize(root).ok())
        .is_some_and(|(path, root)| path.starts_with(root));
    if !inside {
        return Err(bad());
    }
    let read_error = |source| Error::Read {
        path: relative.to_owned(),
        source,
    };
    let size = std::fs::metadata(&path).map_err(read_error)?.len();
    if size > MAX_FILE {
        return Err(Error::TooLarge(relative.to_owned()));
    }
    std::fs::read_to_string(&path).map_err(read_error)
}
