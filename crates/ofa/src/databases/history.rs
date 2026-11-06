//! A connection's query history: `databases/<id>/history.jsonl`, one JSON
//! string per line, oldest first. A query that runs again moves to the end
//! rather than repeating. Every function here touches the disk: call them
//! from a worker.

use super::{Error, Result, files};
use std::path::{Path, PathBuf};

/// The most queries kept per connection.
pub(crate) const MAX_ENTRIES: usize = 100;

fn path(root: &Path, id: &str) -> PathBuf {
    files::folder(root, id).join("history.jsonl")
}

/// Connection `id`'s queries, oldest first; none when it has no history.
/// A line that is not a JSON string is skipped rather than failing the list.
pub(crate) fn load(root: &Path, id: &str) -> Result<Vec<String>> {
    let path = path(root, id);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => return Err(Error::Read { path, source }),
    };
    Ok(text
        .lines()
        .filter_map(|line| serde_json::from_str::<String>(line).ok())
        .collect())
}

/// Records `sql` as connection `id`'s newest query and returns the history.
pub(crate) fn push(root: &Path, id: &str, sql: &str) -> Result<Vec<String>> {
    let mut entries = load(root, id)?;
    entries.retain(|entry| entry != sql);
    entries.push(sql.to_owned());
    let excess = entries.len().saturating_sub(MAX_ENTRIES);
    entries.drain(..excess);
    let text: String = entries
        .iter()
        .filter_map(|entry| serde_json::to_string(entry).ok())
        .map(|line| line + "\n")
        .collect();
    let folder = files::folder(root, id);
    std::fs::create_dir_all(&folder).map_err(|source| Error::Write {
        path: folder,
        source,
    })?;
    let path = path(root, id);
    std::fs::write(&path, text).map_err(|source| Error::Write { path, source })?;
    Ok(entries)
}
