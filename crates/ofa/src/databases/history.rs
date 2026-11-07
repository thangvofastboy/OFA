//! A connection's query history: `databases/<id>/history.jsonl`, one JSON
//! string per line, oldest first. A query that runs again moves to the end
//! rather than repeating. Every function here touches the disk: call them
//! from a worker.
//!
//! A query that would put a password in the file, or one too long to read
//! back as a line, is run but not kept. The file is written whole through a
//! private temporary file, so a crash never leaves half of it.

use super::{Error, Result, files};
use std::{
    io::Write,
    path::{Path, PathBuf},
};

/// The most queries kept per connection.
pub(crate) const MAX_ENTRIES: usize = 100;
/// The longest query kept; a longer one belongs in a SQL file.
pub(crate) const MAX_ENTRY_BYTES: usize = 8 * 1024;

/// Whether `sql` may be written down: short enough, and with no password in
/// it (`ALTER USER … PASSWORD`, `IDENTIFIED BY`, Redis `AUTH` or
/// `requirepass`).
pub(crate) fn keeps(sql: &str) -> bool {
    let lower = sql.to_ascii_lowercase();
    sql.len() <= MAX_ENTRY_BYTES
        && !["password", "identified by", "requirepass"]
            .iter()
            .any(|word| lower.contains(word))
        && !lower
            .lines()
            .any(|line| line.trim_start().starts_with("auth "))
}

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
    if !keeps(sql) {
        return Ok(entries);
    }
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
    let path = path(root, id);
    let write = |source| Error::Write {
        path: path.clone(),
        source,
    };
    std::fs::create_dir_all(&folder).map_err(write)?;
    // Made owner-only, then moved over the old file in one step.
    let mut file = tempfile::NamedTempFile::new_in(&folder).map_err(write)?;
    file.write_all(text.as_bytes()).map_err(write)?;
    file.persist(&path).map_err(|error| write(error.error))?;
    Ok(entries)
}
