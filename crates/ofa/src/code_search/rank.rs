//! Ranking an index's symbols or files against a query, off the UI thread
//! for a large checkout. Scoring is nucleo's fzf algorithm, as the palette
//! uses; only the best hits are kept, and only they get highlights. Files
//! the project excludes from search, and their definitions, are left out.

use crate::{code_index::Index, search_scope::Matcher as Excluded};
use nucleo_matcher::{
    Config, Matcher, Utf32Str,
    pattern::{CaseMatching, Normalization, Pattern},
};
use std::ops::Range;

/// The most rows a search lists.
pub(super) const MAX_HITS: usize = 500;
const MAX_QUERY_CHARS: usize = 256;

/// What the search lists.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Mode {
    /// Files and symbols together, by how well they match, as an IDE's
    /// Search Everywhere.
    All,
    #[default]
    Symbols,
    Files,
    /// Every line holding the text: Find in Files.
    Text,
    /// The files opened most recently, newest first.
    Recent,
}

impl Mode {
    pub(super) const ALL: &[Self] = &[
        Self::All,
        Self::Symbols,
        Self::Files,
        Self::Text,
        Self::Recent,
    ];

    pub(super) fn label(self) -> &'static str {
        match self {
            Self::All => crate::i18n::trk("All"),
            Self::Symbols => crate::i18n::trk("Symbols"),
            Self::Files => crate::i18n::trk("Files"),
            Self::Text => crate::i18n::trk("Text"),
            Self::Recent => crate::i18n::trk("Recent"),
        }
    }

    /// The tab after this one, round to the first.
    pub(super) fn next(self) -> Self {
        let at = Self::ALL.iter().position(|mode| *mode == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }
}

/// A query, and the line a `path:line` query names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Query {
    pub(super) text: String,
    pub(crate) line: Option<u32>,
}

impl Query {
    /// Reads `text`, bounded; in Files mode a trailing `:line` is the line
    /// to open at, as an editor's quick open reads it.
    pub(crate) fn parse(text: &str, mode: Mode) -> Self {
        let end = text
            .char_indices()
            .nth(MAX_QUERY_CHARS)
            .map_or(text.len(), |(start, _)| start);
        let mut text = text[..end].trim();
        let mut line = None;
        if matches!(mode, Mode::Files | Mode::Recent)
            && let Some((path, number)) = text.rsplit_once(':')
            && let Ok(number) = number.parse::<u32>()
        {
            text = path;
            line = Some(number);
        }
        Self {
            text: text.split_whitespace().collect::<Vec<_>>().join(" "),
            line,
        }
    }
}

/// One listed row: a symbol or a file, by its index in the index, and the
/// byte ranges of its label the query matched.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Hit {
    /// What `item` counts: files or symbols.
    pub(crate) of: Mode,
    pub(crate) item: usize,
    pub(super) highlights: Vec<Range<usize>>,
}

/// The text a row is matched by and labelled with.
pub(super) fn label(index: &Index, of: Mode, item: usize) -> &str {
    match of {
        Mode::Symbols => index.symbols().get(item).map_or("", |s| s.name.as_str()),
        Mode::Files | Mode::All | Mode::Text | Mode::Recent => {
            index.files().get(item).map_or("", String::as_str)
        }
    }
}

/// Whether `item` lies in a file the project excludes, or outside `scope`,
/// a folder of the project.
fn hidden(index: &Index, of: Mode, item: usize, excluded: &Excluded, scope: Option<&str>) -> bool {
    let file = match of {
        Mode::Symbols => index.symbols().get(item).map(|symbol| symbol.file),
        _ => Some(item),
    };
    let Some(path) = file.and_then(|file| index.files().get(file)) else {
        return true;
    };
    excluded.excludes(path) || scope.is_some_and(|scope| !within(path, scope))
}

/// Whether `path` is `scope`, a folder, or under it.
pub(crate) fn within(path: &str, scope: &str) -> bool {
    scope.is_empty()
        || path
            .strip_prefix(scope)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The rows an empty query lists: the uncommitted changes newest first, or
/// the definitions in them, then the rest in index order.
fn unranked(index: &Index, mode: Mode) -> Vec<usize> {
    let changed = index.changes().iter().map(|change| change.file);
    match mode {
        Mode::Files | Mode::All | Mode::Text | Mode::Recent => changed
            .chain((0..index.files().len()).filter(|&file| index.change(file).is_none()))
            .take(MAX_HITS)
            .collect(),
        Mode::Symbols => {
            // Definitions are in file order, so each file's are one run.
            let symbols = index.symbols();
            let of = |file: usize| {
                symbols.partition_point(|symbol| symbol.file < file)
                    ..symbols.partition_point(|symbol| symbol.file <= file)
            };
            changed
                .flat_map(of)
                .chain(
                    (0..symbols.len()).filter(|&item| index.change(symbols[item].file).is_none()),
                )
                .take(MAX_HITS)
                .collect()
        }
    }
}

/// The best rows of `index` for `query`, best first, leaving out what
/// `excluded` or `scope` hides. Ties keep the shorter label first. An empty
/// query lists [`unranked`] rows. All merges files and symbols by score;
/// Text has no rows here, since its lines come from the files themselves.
pub(crate) fn rank(
    index: &Index,
    mode: Mode,
    query: &Query,
    excluded: &Excluded,
    scope: Option<&str>,
    recent: &[usize],
) -> Vec<Hit> {
    let of = match mode {
        Mode::Text => return Vec::new(),
        // Recent files in the order they were opened, or by how well they
        // match once something is typed.
        Mode::Recent if query.text.is_empty() => {
            return recent
                .iter()
                .filter(|&&item| !hidden(index, Mode::Files, item, excluded, scope))
                .map(|&item| Hit {
                    of: Mode::Files,
                    item,
                    highlights: Vec::new(),
                })
                .collect();
        }
        Mode::Recent => {
            return scored(index, Mode::Files, query, excluded, scope)
                .into_iter()
                .map(|(_, hit)| hit)
                .filter(|hit| recent.contains(&hit.item))
                .collect();
        }
        Mode::All if query.text.is_empty() => Mode::Files,
        Mode::All => {
            let mut both = scored(index, Mode::Symbols, query, excluded, scope);
            both.extend(scored(index, Mode::Files, query, excluded, scope));
            both.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
            return both
                .into_iter()
                .take(MAX_HITS)
                .map(|(_, hit)| hit)
                .collect();
        }
        mode => mode,
    };
    if query.text.is_empty() {
        return unranked(index, of)
            .into_iter()
            .filter(|&item| !hidden(index, of, item, excluded, scope))
            .map(|item| Hit {
                of,
                item,
                highlights: Vec::new(),
            })
            .collect();
    }
    scored(index, of, query, excluded, scope)
        .into_iter()
        .map(|(_, hit)| hit)
        .collect()
}

/// The best `MAX_HITS` rows of one kind, `of`, with their scores.
fn scored(
    index: &Index,
    of: Mode,
    query: &Query,
    excluded: &Excluded,
    scope: Option<&str>,
) -> Vec<(u32, Hit)> {
    let count = match of {
        Mode::Symbols => index.symbols().len(),
        _ => index.files().len(),
    };
    let mut matcher = Matcher::new(match of {
        Mode::Symbols => Config::DEFAULT,
        _ => Config::DEFAULT.match_paths(),
    });
    let pattern = Pattern::parse(&query.text, CaseMatching::Smart, Normalization::Smart);
    let mut buffer = Vec::new();
    let mut scored: Vec<(u32, usize, usize)> = (0..count)
        .filter(|&item| !hidden(index, of, item, excluded, scope))
        .filter_map(|item| {
            let text = label(index, of, item);
            let score = pattern.score(Utf32Str::new(text, &mut buffer), &mut matcher)?;
            Some((score, text.len(), item))
        })
        .collect();
    let order = |a: &(u32, usize, usize), b: &(u32, usize, usize)| {
        b.0.cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2))
    };
    if scored.len() > MAX_HITS {
        scored.select_nth_unstable_by(MAX_HITS, order);
        scored.truncate(MAX_HITS);
    }
    scored.sort_unstable_by(order);
    let mut indices = Vec::new();
    scored
        .into_iter()
        .map(|(score, _, item)| {
            let text = label(index, of, item);
            indices.clear();
            pattern.indices(Utf32Str::new(text, &mut buffer), &mut matcher, &mut indices);
            (
                score,
                Hit {
                    of,
                    item,
                    highlights: byte_ranges(text, &mut indices),
                },
            )
        })
        .collect()
}

/// Character indices as merged byte ranges of `text`.
fn byte_ranges(text: &str, indices: &mut Vec<u32>) -> Vec<Range<usize>> {
    indices.sort_unstable();
    indices.dedup();
    let mut ranges: Vec<Range<usize>> = Vec::new();
    let mut wanted = indices.iter().peekable();
    for (position, (start, c)) in text.char_indices().enumerate() {
        let Some(&&next) = wanted.peek() else {
            break;
        };
        if usize::try_from(next).ok() != Some(position) {
            continue;
        }
        wanted.next();
        let end = start + c.len_utf8();
        match ranges.last_mut() {
            Some(last) if last.end == start => last.end = end,
            _ => ranges.push(start..end),
        }
    }
    ranges
}
