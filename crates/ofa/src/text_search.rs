//! Find in Files: every line of a project holding some text, searched on
//! all cores at once. The files are the ones the project's index already
//! lists (Git's tracked and unignored files), less the folders the user
//! excluded, so nothing is walked or filtered twice; each is read, skipped
//! when it looks binary or is too large, and searched whole with a regex
//! built from the query, which for plain text is a literal search on
//! `memchr`. Results are bounded, and a newer query cancels an older one,
//! so typing stays responsive in a project of any size. Blocking: run it
//! on the background executor.
mod index;
mod replace;

pub(crate) use index::{Candidates, Stamp, TextIndex};
use regex::bytes::{Regex, RegexBuilder};
pub(crate) use replace::{Replacement, Undo, replace_all, replace_line};
use std::{
    io::Read,
    ops::Range,
    path::Path,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering},
    },
};

/// Matching lines kept in all, and from one file.
pub(crate) const MAX_HITS: usize = 2_000;
const MAX_FILE_HITS: usize = 200;
/// Larger files are generated or data, and are not searched.
const MAX_FILE_BYTES: u64 = 4 << 20;
/// A NUL in this many leading bytes marks a file as binary.
const BINARY_PROBE: usize = 8 << 10;
/// Characters of a line shown around its match.
const PREVIEW_CHARS: usize = 240;
/// Threads searching or indexing at once.
const MAX_THREADS: usize = 16;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("The search is not a valid regular expression")]
    Pattern(#[source] regex::Error),
    #[error("The search can match empty text, so there is nothing to replace")]
    EmptyMatch,
    #[error("Could not replace the text in {}", path.display())]
    Write {
        path: std::path::PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("The line no longer holds the text")]
    Moved,
}

/// What is looked for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Query {
    pub(crate) text: String,
    pub(crate) case_sensitive: bool,
    pub(crate) whole_word: bool,
    pub(crate) regex: bool,
}

impl Query {
    /// The regex that finds it; plain text is escaped, so it is a literal.
    pub(crate) fn compile(&self) -> Result<Regex, Error> {
        let body = match self.regex {
            true => self.text.clone(),
            false => regex::escape(&self.text),
        };
        let pattern = match self.whole_word {
            true => format!(r"\b(?:{body})\b"),
            false => body,
        };
        RegexBuilder::new(&pattern)
            .case_insensitive(!self.case_sensitive)
            .multi_line(true)
            .size_limit(1 << 20)
            .dfa_size_limit(4 << 20)
            .build()
            .map_err(Error::Pattern)
    }
}

/// One matching line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Hit {
    /// The file, by its place in the list searched.
    pub(crate) file: usize,
    /// 1-based.
    pub(crate) line: u32,
    /// The line, cut to its part around the match.
    pub(crate) preview: String,
    /// The match within `preview`, in bytes.
    pub(crate) found: Range<usize>,
}

#[derive(Debug, Default)]
pub(crate) struct Found {
    pub(crate) hits: Vec<Hit>,
    /// Files read and searched.
    pub(crate) searched: usize,
    /// More lines matched than were kept.
    pub(crate) truncated: bool,
}

/// `file`'s text, or `None` when it is missing, too large, or binary.
fn read(path: &Path) -> Option<(Stamp, Vec<u8>)> {
    let metadata = std::fs::symlink_metadata(path).ok()?;
    read_known(path, &metadata).map(|bytes| (Stamp::of(&metadata), bytes))
}

/// [`read`] for a file already stat'ed as `metadata`.
fn read_known(path: &Path, metadata: &std::fs::Metadata) -> Option<Vec<u8>> {
    if !metadata.is_file() || metadata.len() > MAX_FILE_BYTES {
        return None;
    }
    let mut bytes = Vec::with_capacity(usize::try_from(metadata.len()).ok()?);
    std::fs::File::open(path)
        .ok()?
        .take(MAX_FILE_BYTES)
        .read_to_end(&mut bytes)
        .ok()?;
    let probe = &bytes[..bytes.len().min(BINARY_PROBE)];
    (!probe.contains(&0)).then_some(bytes)
}

/// A trigram index and the files a query's trigrams leave in it, to pass
/// over the rest.
pub(crate) type Narrowing<'a> = (&'a TextIndex, &'a Candidates);

/// The part of `line` around `found`, at most `PREVIEW_CHARS` characters,
/// as text, with where the match falls in it.
fn preview(line: &[u8], found: Range<usize>) -> (String, Range<usize>) {
    let budget = PREVIEW_CHARS * 4;
    let lead = found.start.saturating_sub(budget / 4);
    let end = (found.end + budget).min(line.len()).max(found.end);
    let before = String::from_utf8_lossy(&line[lead..found.start]);
    let matched = String::from_utf8_lossy(&line[found.clone()]);
    let after = String::from_utf8_lossy(&line[found.end..end]);
    // Leading indentation says nothing; the match stays in view.
    let before = match lead {
        0 => before.trim_start().to_owned(),
        _ => format!("\u{2026}{before}"),
    };
    let after: String = after.trim_end().chars().take(PREVIEW_CHARS).collect();
    let start = before.len();
    let text = format!("{before}{matched}{after}");
    (text, start..start + matched.len())
}

/// The matching lines of one file's `bytes`, at most `MAX_FILE_HITS`.
fn search_bytes(file: usize, bytes: &[u8], regex: &Regex) -> Vec<Hit> {
    let mut hits = Vec::new();
    let mut line = 1u32;
    let mut counted = 0;
    let mut last_line = 0;
    for found in regex.find_iter(bytes) {
        if found.start() == found.end() {
            continue;
        }
        line += u32::try_from(
            bytes[counted..found.start()]
                .iter()
                .filter(|b| **b == b'\n')
                .count(),
        )
        .unwrap_or(u32::MAX);
        counted = found.start();
        // One row per line, for its first match.
        if line == last_line {
            continue;
        }
        last_line = line;
        let start = bytes[..found.start()]
            .iter()
            .rposition(|b| *b == b'\n')
            .map_or(0, |at| at + 1);
        let end = bytes[found.end()..]
            .iter()
            .position(|b| *b == b'\n')
            .map_or(bytes.len(), |at| found.end() + at);
        let (text, range) = preview(
            &bytes[start..end],
            found.start() - start..found.end() - start,
        );
        hits.push(Hit {
            file,
            line,
            preview: text,
            found: range,
        });
        if hits.len() >= MAX_FILE_HITS {
            break;
        }
    }
    hits
}

/// Searches `files`, relative to `root`, for `regex`, on several threads,
/// until `MAX_HITS` lines matched or `cancelled` is set. Hits come in file
/// order, then line order.
pub(crate) fn search(
    root: &Path,
    files: &[&str],
    regex: &Regex,
    narrowing: Option<Narrowing>,
    cancelled: &AtomicBool,
) -> Found {
    let next = AtomicUsize::new(0);
    let kept = AtomicUsize::new(0);
    let searched = AtomicUsize::new(0);
    let truncated = AtomicBool::new(false);
    let results: Mutex<Vec<Hit>> = Mutex::new(Vec::new());
    let threads = std::thread::available_parallelism()
        .map_or(4, usize::from)
        .clamp(1, MAX_THREADS);
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    if cancelled.load(Ordering::Relaxed) || kept.load(Ordering::Relaxed) >= MAX_HITS
                    {
                        if kept.load(Ordering::Relaxed) >= MAX_HITS {
                            truncated.store(true, Ordering::Relaxed);
                        }
                        return;
                    }
                    let file = next.fetch_add(1, Ordering::Relaxed);
                    let Some(path) = files.get(file) else {
                        return;
                    };
                    let full = root.join(path);
                    let Ok(metadata) = std::fs::symlink_metadata(&full) else {
                        continue;
                    };
                    if narrowing.is_some_and(|(index, candidates)| {
                        index.rules_out(path, Stamp::of(&metadata), candidates)
                    }) {
                        continue;
                    }
                    let Some(bytes) = read_known(&full, &metadata) else {
                        continue;
                    };
                    searched.fetch_add(1, Ordering::Relaxed);
                    let hits = search_bytes(file, &bytes, regex);
                    if hits.is_empty() {
                        continue;
                    }
                    kept.fetch_add(hits.len(), Ordering::Relaxed);
                    if let Ok(mut results) = results.lock() {
                        results.extend(hits);
                    }
                }
            });
        }
    });
    let mut hits = results.into_inner().unwrap_or_default();
    hits.sort_by_key(|hit| (hit.file, hit.line));
    let over = hits.len() > MAX_HITS;
    hits.truncate(MAX_HITS);
    Found {
        hits,
        searched: searched.into_inner(),
        truncated: over || truncated.into_inner(),
    }
}

#[cfg(test)]
mod tests;
