//! Saved database connections: PostgreSQL, MySQL or MariaDB, SQLite and
//! Redis. The list lives in `databases.toml` beside the GUI config, without
//! passwords; those sit in the system keyring (`secret`). Opening one runs the
//! database's own client in a new terminal tab, and each connection keeps its
//! SQL in files the code tab edits (`files`).
//!
//! Nothing a user typed is ever part of a line typed into a shell: each kind
//! has one fixed line (`launch`), and every value reaches it through the tab's
//! environment. The checks here still keep control characters and odd host
//! names out, so a hand-edited file cannot carry them into that environment.

pub(crate) mod files;
pub(crate) mod history;
pub(crate) mod launch;
pub(crate) mod query;
pub(crate) mod secret;
pub(crate) mod store;
mod tab;

pub(crate) use tab::Job;

#[cfg(test)]
mod tests;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The longest name, user, database or host a connection keeps.
const MAX_FIELD: usize = 128;
/// The longest id: it names a folder and a keyring map key.
pub(crate) const MAX_ID: usize = 48;

/// The kinds of database a connection can be.
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    #[default]
    Postgres,
    Mysql,
    Sqlite,
    Redis,
}

impl Kind {
    /// In the order the form offers them.
    pub(crate) const ALL: &[Self] = &[Self::Postgres, Self::Mysql, Self::Sqlite, Self::Redis];

    /// The name shown for the kind.
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Mysql => "MySQL / MariaDB",
            Self::Postgres => "PostgreSQL",
            Self::Redis => "Redis",
            Self::Sqlite => "SQLite",
        }
    }

    /// The port a new connection of this kind starts with; SQLite has none.
    pub(crate) fn default_port(self) -> Option<u16> {
        match self {
            Self::Mysql => Some(3306),
            Self::Postgres => Some(5432),
            Self::Redis => Some(6379),
            Self::Sqlite => None,
        }
    }

    /// Whether the kind is a file on this machine rather than a server.
    pub(crate) fn is_file(self) -> bool {
        self == Self::Sqlite
    }
}

/// One saved connection. A server kind uses `host`, `port`, `user` and
/// `database` (Redis's database is its number); SQLite uses `path`.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Connection {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) kind: Kind,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) host: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) port: Option<u16>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) user: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub(crate) database: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) path: Option<PathBuf>,
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("another database tab is still opening")]
    Busy,
    /// The client's own words, which name it.
    #[error("{detail}")]
    ClientFailed {
        client: &'static str,
        detail: String,
    },
    #[error("{0} is not installed on this machine")]
    ClientMissing(&'static str),
    #[error("a connection named {0:?} already exists")]
    Duplicate(String),
    #[error("{} already exists", .0.display())]
    FileExists(PathBuf),
    #[error("{} already holds as many query files as it can", .0.display())]
    FolderFull(PathBuf),
    #[error(
        "the client finished, but a program it started still holds its output; stop that program and run again"
    )]
    Held,
    #[error("{field} is not a value a connection can keep")]
    Invalid { field: &'static str },
    #[error("the system keyring is unavailable, so the password was not saved")]
    KeyringUnavailable(#[source] Box<crate::Error>),
    #[error("the config folder could not be found")]
    NoConfigFolder,
    #[error("Redis keeps keys, not tables")]
    NoSchema,
    #[error("no connection is named {0:?}")]
    NotFound(String),
    #[error("open a workspace first")]
    NoWorkspace,
    #[error("{} is not a valid connection list", path.display())]
    Parse {
        path: PathBuf,
        #[source]
        source: Box<toml::de::Error>,
    },
    #[error("the saved passwords in the keyring could not be read")]
    Passwords(#[source] serde_json::Error),
    #[error("the query is too large to run here")]
    QueryTooLarge,
    #[error("could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("a SQLite file or a SQL file is on this machine; switch to it to open this")]
    Remote,
    #[error("the daemon refused the database tab")]
    Request(#[source] std::sync::Arc<crate::Error>),
    #[error("could not save the connection list")]
    Serialize(#[source] toml::ser::Error),
    #[error("could not start the database client")]
    Spawn(#[source] std::io::Error),
    #[error("the database did not answer in time")]
    TimedOut,
    #[error("{} is too large to be a connection list", path.display())]
    TooLarge { path: PathBuf },
    #[error("could not write {}", path.display())]
    Write {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    // keep-sorted end
}

pub type Result<T> = std::result::Result<T, Error>;

/// Held while the list or the password map is read, changed and written, so
/// two saves from any window of this app never interleave.
pub(crate) fn edit_lock() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The folder `config-gpui.toml` is in, which holds the list and the files.
fn config_folder() -> Result<PathBuf> {
    crate::config::Config::path()
        .ok()
        .and_then(|path| path.parent().map(Path::to_path_buf))
        .ok_or(Error::NoConfigFolder)
}

/// No control character anywhere: values reach a shell's environment.
fn plain(text: &str) -> bool {
    !text.chars().any(char::is_control)
}

/// A host name or address: letters, digits, `.`, `-`, `_`, and the `:` and
/// brackets of an IPv6 address.
fn host_like(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= MAX_FIELD
        && !text.starts_with('-')
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ':' | '[' | ']'))
}

/// An id: lowercase letters, digits, `-` and `_`, as a folder name.
pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= MAX_ID
        && !id.starts_with(['-', '_'])
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_'))
}

/// An id made from `name`: lowercase, with every other run of characters a
/// single `-`, and `db` when nothing is left.
pub(crate) fn id_from(name: &str) -> String {
    let mut id = String::new();
    for c in name.chars().flat_map(char::to_lowercase) {
        if c.is_ascii_lowercase() || c.is_ascii_digit() {
            id.push(c);
        } else if !id.is_empty() && !id.ends_with('-') {
            id.push('-');
        }
    }
    let id: String = id.trim_end_matches('-').chars().take(MAX_ID).collect();
    if id.is_empty() { "db".to_owned() } else { id }
}

impl Connection {
    /// Refuses a connection whose fields a client could not use, or that
    /// would carry a control character or an option-like host into a shell.
    pub(crate) fn validate(&self) -> Result<()> {
        let invalid = |field| Err(Error::Invalid { field });
        if !valid_id(&self.id) {
            return invalid("id");
        }
        let name = self.name.trim();
        if name.is_empty() || name.len() > MAX_FIELD || !plain(name) {
            return invalid("name");
        }
        if self.kind.is_file() {
            return match &self.path {
                Some(path) if path.is_absolute() && plain(&path.to_string_lossy()) => Ok(()),
                _ => invalid("path"),
            };
        }
        if !host_like(&self.host) {
            return invalid("host");
        }
        if self.port == Some(0) {
            return invalid("port");
        }
        for (field, value) in [("user", &self.user), ("database", &self.database)] {
            if value.len() > MAX_FIELD || !plain(value) {
                return invalid(field);
            }
        }
        if self.kind == Kind::Redis
            && !self.database.is_empty()
            && self.database.parse::<u16>().is_err()
        {
            return invalid("database");
        }
        Ok(())
    }

    /// The port this connection uses: its own, else its kind's default.
    pub(crate) fn port(&self) -> Option<u16> {
        self.port.or(self.kind.default_port())
    }

    /// A one-line summary: `user@host:port/database`, or the SQLite file.
    pub(crate) fn summary(&self) -> String {
        if self.kind.is_file() {
            return self
                .path
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_default();
        }
        let user = if self.user.is_empty() {
            String::new()
        } else {
            format!("{}@", self.user)
        };
        let port = self
            .port()
            .map(|port| format!(":{port}"))
            .unwrap_or_default();
        let database = if self.database.is_empty() {
            String::new()
        } else {
            format!("/{}", self.database)
        };
        format!("{user}{}{port}{database}", self.host)
    }
}
