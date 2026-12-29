//! `search`, answered by this process: Go to Symbol and Go to File over the
//! current directory's checkout, indexed and ranked as the app's picker does.
use super::Output;
use crate::{
    code_index::{self, Index},
    code_search::{Mode, Query, rank},
    control::ErrorCode,
};
use serde::Serialize;
use std::{path::Path, sync::atomic::AtomicBool};

/// One match: a file, or a definition in one. Paths are relative to the
/// checkout's root.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Found {
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<&'static str>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(super) struct Results {
    pub root: String,
    pub matches: Vec<Found>,
    /// Whether the index hit a size limit and left files out.
    pub truncated: bool,
}

/// The best `limit` matches of `query` in `index`, best first.
/// Files the app's user excluded from search are left out here too.
pub(super) fn find(index: &Index, files: bool, query: &str, limit: usize) -> Vec<Found> {
    let mode = if files { Mode::Files } else { Mode::Symbols };
    let query = Query::parse(query, mode);
    let excluded = crate::search_scope::Exclusions::read_matcher(index.root());
    rank(index, mode, &query, &excluded, None, &[])
        .into_iter()
        .filter_map(|hit| match hit.of {
            Mode::Files => Some(Found {
                path: index.files().get(hit.item)?.clone(),
                line: query.line,
                name: None,
                kind: None,
            }),
            Mode::Symbols => {
                let symbol = index.symbols().get(hit.item)?;
                Some(Found {
                    path: index.files().get(symbol.file)?.clone(),
                    line: Some(symbol.line),
                    name: Some(symbol.name.clone()),
                    kind: Some(symbol.kind.label()),
                })
            }
            Mode::All | Mode::Text | Mode::Recent => None,
        })
        .take(limit)
        .collect()
}

pub(super) fn text(matches: &[Found]) -> String {
    matches
        .iter()
        .map(|found| {
            let mut line = found.path.clone();
            if let Some(number) = found.line {
                line.push_str(&format!(":{number}"));
            }
            if let Some(name) = &found.name {
                line.push_str(&format!("  {name}"));
            }
            if let Some(kind) = found.kind {
                line.push_str(&format!(" ({kind})"));
            }
            line
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Indexes the checkout holding `dir` and searches it. Blocking, which the
/// command line may be.
pub(super) fn search_in(
    dir: &Path,
    files: bool,
    query: &str,
    limit: usize,
) -> crate::Result<Output> {
    let cancelled = AtomicBool::new(false);
    let dir = dir.to_str().ok_or_else(|| crate::Error::ControlRejected {
        code: ErrorCode::InvalidRequest,
        message: "The current directory's path is not UTF-8".into(),
    })?;
    let root = code_index::checkout_root(dir, &cancelled)?;
    let index = Index::build(&root, &cancelled)?;
    let results = Results {
        root: root.display().to_string(),
        matches: find(&index, files, query, limit),
        truncated: index.truncated(),
    };
    if results.matches.is_empty() {
        let what = if files { "file" } else { "symbol" };
        return Ok(Output::data(
            format!("No {what} in {} matches {query}", results.root),
            &results,
        )?
        .nothing());
    }
    Output::data(text(&results.matches), &results)
}

const MAX_CODE_READ_BYTES: usize = 32 * 1024;
const MAX_CODE_READ_LINES: usize = 400;

/// Reads a bounded UTF-8 slice of `path` inside `root` (or the caller's
/// checkout), rejecting absolute paths, `..`, symlinks escaping the checkout,
/// and binary NUL content.
pub(crate) fn code_read_in(
    root: &Path,
    path: &Path,
    start: usize,
    lines: usize,
) -> crate::Result<Output> {
    use std::{io::Read as _, path::Component};
    if !path
        .components()
        .all(|part| matches!(part, Component::Normal(_) | Component::CurDir))
    {
        return Err(crate::Error::ControlRejected {
            code: ErrorCode::InvalidRequest,
            message: "Path must stay inside the checkout".into(),
        });
    }
    let root = root
        .canonicalize()
        .map_err(|error| crate::Error::ControlRejected {
            code: ErrorCode::NotFound,
            message: format!("Checkout not found: {error}"),
        })?;
    let full = root
        .join(path)
        .canonicalize()
        .map_err(|error| crate::Error::ControlRejected {
            code: ErrorCode::NotFound,
            message: format!("Cannot open {}: {error}", path.display()),
        })?;
    if !full.starts_with(&root) {
        return Err(crate::Error::ControlRejected {
            code: ErrorCode::InvalidRequest,
            message: "Path escapes the checkout".into(),
        });
    }
    if !full.is_file() {
        return Err(crate::Error::ControlRejected {
            code: ErrorCode::InvalidRequest,
            message: "Path is not a regular file".into(),
        });
    }
    let file = std::fs::File::open(&full).map_err(|error| crate::Error::ControlRejected {
        code: ErrorCode::Failed,
        message: format!("Cannot read {}: {error}", path.display()),
    })?;
    let mut bytes = Vec::new();
    file.take((MAX_CODE_READ_BYTES * 4) as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| crate::Error::ControlRejected {
            code: ErrorCode::Failed,
            message: format!("Cannot read {}: {error}", path.display()),
        })?;
    if bytes.contains(&0) {
        return Err(crate::Error::ControlRejected {
            code: ErrorCode::InvalidRequest,
            message: "Binary files cannot be displayed".into(),
        });
    }
    let text = String::from_utf8(bytes).map_err(|_| crate::Error::ControlRejected {
        code: ErrorCode::InvalidRequest,
        message: "File is not valid UTF-8".into(),
    })?;
    let start_line = start.max(1);
    let max_lines = lines.clamp(1, MAX_CODE_READ_LINES);
    let mut content = String::new();
    let mut count = 0usize;
    let mut truncated = false;
    for (idx, line) in text.lines().enumerate() {
        let line_no = idx + 1;
        if line_no < start_line {
            continue;
        }
        if count >= max_lines {
            truncated = true;
            break;
        }
        if content.len() + line.len() + 1 > MAX_CODE_READ_BYTES {
            truncated = true;
            break;
        }
        if !content.is_empty() {
            content.push('\n');
        }
        content.push_str(line);
        count += 1;
    }
    let shown = path.display().to_string();
    let json = serde_json::json!({
        "path": shown,
        "start": start_line,
        "lines": count,
        "truncated": truncated,
        "content": content,
    });
    Output::data(json["content"].as_str().unwrap_or_default(), &json)
}

pub(crate) fn code_read(
    path: &Path,
    repo: Option<&Path>,
    start: usize,
    lines: usize,
    context: &crate::control::Context,
) -> crate::Result<Output> {
    let base = match repo {
        Some(repo) => repo.to_path_buf(),
        None => context.base_dir()?,
    };
    code_read_in(&base, path, start, lines)
}

pub(crate) fn search(
    files: bool,
    query: &str,
    limit: usize,
    repo: Option<&Path>,
    context: &crate::control::Context,
) -> crate::Result<Output> {
    let base = match repo {
        Some(repo) => repo.to_path_buf(),
        None => context.base_dir()?,
    };
    search_in(&base, files, query, limit)
}

#[cfg(test)]
mod tests;
