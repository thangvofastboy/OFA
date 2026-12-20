//! `databases.toml` beside the GUI config: the saved connections, as
//! `[[connection]]` tables a person can also edit by hand. It never holds a
//! password. Every function here touches the disk: call them from a worker.

use super::{Connection, Error, Result};
use serde::{Deserialize, Serialize};
use std::{
    io::{Read, Write},
    path::{Path, PathBuf},
};

/// The file's name, beside `config-gpui.toml`.
const FILE: &str = "databases.toml";
/// Larger than any hand-kept list; past it the file is refused, not read whole.
const MAX_FILE: u64 = 256 * 1024;
/// The most connections kept.
pub(crate) const MAX_CONNECTIONS: usize = 200;

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct List {
    #[serde(default, rename = "connection")]
    connections: Vec<Connection>,
}

/// Where the list lives.
pub(crate) fn path() -> Result<PathBuf> {
    super::config_folder().map(|folder| folder.join(FILE))
}

/// Every entry in `path` as written, valid or not; a missing file is an
/// empty list. A change is made to this list and written back, so an entry
/// the app cannot use yet, such as one fixed by hand later, is kept.
pub(crate) fn load_raw(path: &Path) -> Result<Vec<Connection>> {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(Error::Read {
                path: path.to_owned(),
                source,
            });
        }
    };
    let mut text = String::new();
    file.take(MAX_FILE + 1)
        .read_to_string(&mut text)
        .map_err(|source| Error::Read {
            path: path.to_owned(),
            source,
        })?;
    if text.len() as u64 > MAX_FILE {
        return Err(Error::TooLarge {
            path: path.to_owned(),
        });
    }
    let list: List = toml::from_str(&text).map_err(|source| Error::Parse {
        path: path.to_owned(),
        source: Box::new(source),
    })?;
    Ok(list.connections)
}

/// The connections in `path` the app can use: an entry that is not valid,
/// or repeats an id, is left out rather than failing the rest.
pub(crate) fn load(path: &Path) -> Result<Vec<Connection>> {
    let mut kept: Vec<Connection> = Vec::new();
    for connection in load_raw(path)? {
        if connection.validate().is_ok() && !kept.iter().any(|other| other.id == connection.id) {
            kept.push(connection);
        }
    }
    kept.truncate(MAX_CONNECTIONS);
    Ok(kept)
}

/// Writes `connections` to `path` whole, through a temporary file in the same
/// folder, so a crash never leaves half a list.
pub(crate) fn save(path: &Path, connections: &[Connection]) -> Result<()> {
    let list = List {
        connections: connections.to_vec(),
    };
    let text = toml::to_string(&list).map_err(Error::Serialize)?;
    let write = |source| Error::Write {
        path: path.to_owned(),
        source,
    };
    // rename(2) replaces a symlink instead of writing through it, so write
    // to the file the link points at. A missing path keeps its own name.
    let target = std::fs::canonicalize(path).unwrap_or_else(|_| path.to_owned());
    let folder = target
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    std::fs::create_dir_all(folder).map_err(write)?;
    let mut file = tempfile::NamedTempFile::new_in(folder).map_err(write)?;
    file.write_all(text.as_bytes()).map_err(write)?;
    file.persist(&target).map_err(|error| write(error.error))?;
    Ok(())
}

/// `connections` with `connection` added, or replacing the one with its id.
/// A new connection may not take another's name.
pub(crate) fn upsert(
    connections: &[Connection],
    connection: Connection,
) -> Result<Vec<Connection>> {
    connection.validate()?;
    let name = connection.name.trim();
    if connections
        .iter()
        .any(|other| other.id != connection.id && other.name.trim().eq_ignore_ascii_case(name))
    {
        return Err(Error::Duplicate(name.to_owned()));
    }
    let mut next = connections.to_vec();
    if let Some(slot) = next.iter_mut().find(|other| other.id == connection.id) {
        *slot = connection;
    } else if next.len() < MAX_CONNECTIONS {
        next.push(connection);
    } else {
        return Err(Error::Invalid {
            field: "connections",
        });
    }
    Ok(next)
}

/// An id for a new connection called `name`, not taken by any in `connections`.
pub(crate) fn new_id(connections: &[Connection], name: &str) -> String {
    let base = super::id_from(name);
    let taken = |id: &str| connections.iter().any(|other| other.id == id);
    if !taken(&base) {
        return base;
    }
    // Room for a `-N` suffix within the longest id.
    let stem: String = base.chars().take(super::MAX_ID - 6).collect();
    let stem = stem.trim_end_matches('-');
    (2..)
        .map(|n| format!("{stem}-{n}"))
        .find(|id| !taken(id))
        .unwrap_or(base)
}
