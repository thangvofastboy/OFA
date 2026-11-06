//! Each connection's SQL files: `databases/<id>/*.sql` beside the GUI config,
//! edited in the code tab and run through the connection's client. Deleting a
//! connection leaves its files, which are the user's work; a connection made
//! again under the same name finds them. Every function here touches the
//! disk: call them from a worker.

use super::{Error, Result};
use std::path::{Path, PathBuf};

/// The most files a connection's list shows.
const MAX_FILES: usize = 200;
/// The most entries a folder is read for; a folder fuller than this is not
/// one a person keeps by hand.
const MAX_SCANNED: usize = 10_000;
/// What a new file starts with, so the editor opens on something to change.
const STARTER: &str = "-- Write a query, save, and run it from the Databases panel.\n";

/// The folder that holds every connection's files.
pub(crate) fn root() -> Result<PathBuf> {
    super::config_folder().map(|folder| folder.join("databases"))
}

/// Connection `id`'s folder under `root`. The id was validated, so it is a
/// single plain path segment.
pub(crate) fn folder(root: &Path, id: &str) -> PathBuf {
    root.join(id)
}

/// The `.sql` files in connection `id`'s folder, by name; none when the
/// folder does not exist yet.
pub(crate) fn list(root: &Path, id: &str) -> Result<Vec<PathBuf>> {
    let folder = folder(root, id);
    let entries = match std::fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(Error::Read {
                path: folder,
                source,
            });
        }
    };
    // Sorted before the cut, so the list is the first files by name.
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "sql") && path.is_file())
        .take(MAX_SCANNED)
        .collect();
    files.sort();
    files.truncate(MAX_FILES);
    Ok(files)
}

/// Makes a new, empty-but-for-a-comment file in connection `id`'s folder,
/// named `query.sql`, `query-2.sql`, and so on, and returns its path.
pub(crate) fn create(root: &Path, id: &str) -> Result<PathBuf> {
    let folder = folder(root, id);
    let write = |path: &Path, source| Error::Write {
        path: path.to_owned(),
        source,
    };
    std::fs::create_dir_all(&folder).map_err(|source| write(&folder, source))?;
    for n in 1..=MAX_FILES {
        let name = if n == 1 {
            "query.sql".to_owned()
        } else {
            format!("query-{n}.sql")
        };
        let path = folder.join(name);
        // `create_new` refuses an existing file, so two creations never share one.
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                use std::io::Write;
                file.write_all(STARTER.as_bytes())
                    .map_err(|source| write(&path, source))?;
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(source) => return Err(write(&path, source)),
        }
    }
    Err(Error::FolderFull(folder))
}

/// The longest file name a rename takes.
const MAX_NAME: usize = 100;

/// `typed` as a file name in a connection's folder: one plain segment, not
/// hidden, ending in `.sql` (added when missing).
pub(crate) fn file_name(typed: &str) -> Result<String> {
    let typed = typed.trim();
    let name = if typed.ends_with(".sql") {
        typed.to_owned()
    } else {
        format!("{typed}.sql")
    };
    let stem = name.trim_end_matches(".sql");
    if stem.is_empty()
        || name.len() > MAX_NAME
        || name.starts_with('.')
        || name.contains(['/', '\\'])
        || !super::plain(&name)
    {
        return Err(Error::Invalid { field: "file name" });
    }
    Ok(name)
}

/// Renames `path` to `typed` in the same folder; never over another file.
pub(crate) fn rename(path: &Path, typed: &str) -> Result<PathBuf> {
    let target = path.with_file_name(file_name(typed)?);
    if target == path {
        return Ok(target);
    }
    // A change of case only is the same file on macOS and Windows; on Linux
    // it may be another file, which the check below must keep.
    let same = cfg!(any(target_os = "macos", windows))
        && target.as_os_str().eq_ignore_ascii_case(path.as_os_str());
    // shortcut: checked then renamed, so a file made in between is replaced;
    // fine for a folder only this app and its user write.
    if !same && target.exists() {
        return Err(Error::FileExists(target));
    }
    std::fs::rename(path, &target).map_err(|source| Error::Write {
        path: target.clone(),
        source,
    })?;
    Ok(target)
}

/// Copies `path` to `<name>-copy.sql`, `<name>-copy-2.sql`, and so on, and
/// returns the copy's path.
pub(crate) fn duplicate(path: &Path) -> Result<PathBuf> {
    let text = read(path)?;
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    for n in 1..=MAX_FILES {
        let name = if n == 1 {
            format!("{stem}-copy.sql")
        } else {
            format!("{stem}-copy-{n}.sql")
        };
        let target = path.with_file_name(name);
        let write = |source| Error::Write {
            path: target.clone(),
            source,
        };
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)
        {
            Ok(mut file) => {
                use std::io::Write;
                file.write_all(text.as_bytes()).map_err(write)?;
                return Ok(target);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(source) => return Err(write(source)),
        }
    }
    Err(Error::FolderFull(path.parent().unwrap_or(path).to_owned()))
}

/// Deletes `path`.
pub(crate) fn remove(path: &Path) -> Result<()> {
    std::fs::remove_file(path).map_err(|source| Error::Write {
        path: path.to_owned(),
        source,
    })
}

/// `path`'s text, refused past [`super::query::MAX_SQL`].
pub(crate) fn read(path: &Path) -> Result<String> {
    use std::io::Read;
    let failed = |source| Error::Read {
        path: path.to_owned(),
        source,
    };
    let file = std::fs::File::open(path).map_err(failed)?;
    let mut text = String::new();
    file.take(super::query::MAX_SQL as u64 + 1)
        .read_to_string(&mut text)
        .map_err(failed)?;
    if text.len() > super::query::MAX_SQL {
        return Err(Error::QueryTooLarge);
    }
    Ok(text)
}
