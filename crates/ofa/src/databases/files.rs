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
