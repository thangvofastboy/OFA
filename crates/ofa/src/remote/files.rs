//! Files the phone sends to an agent, kept on this machine so their path can
//! be pasted: in the state directory's `phone-files`, readable by this user
//! only, under a cleaned name and a time stamp, the newest [`KEEP`] kept.
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

/// How many sent files stay; older ones go when a new one arrives.
pub(crate) const KEEP: usize = 50;
const MAX_NAME: usize = 80;

/// Why a sent file could not be kept.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error("This machine has no state directory to keep the file in")]
    NoDirectory,
    #[error("Cannot keep the file the phone sent")]
    Write(#[source] io::Error),
}

/// `name` reduced to letters, digits, `.`, `-` and `_`, so the path pastes
/// without quoting and cannot leave its directory.
pub(crate) fn clean(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_') {
                c
            } else {
                '_'
            }
        })
        .take(MAX_NAME)
        .collect();
    let cleaned = cleaned.trim_start_matches('.').to_owned();
    if cleaned.is_empty() {
        "file".into()
    } else {
        cleaned
    }
}

/// Writes `bytes` as a new file named after `name` and returns its path.
pub(crate) fn keep(name: &str, bytes: &[u8]) -> Result<PathBuf, FileError> {
    let dir = crate::preferences::state_dir()
        .ok_or(FileError::NoDirectory)?
        .join("phone-files");
    keep_in(&dir, name, bytes)
}

pub(crate) fn keep_in(dir: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf, FileError> {
    create_private_dir(dir).map_err(FileError::Write)?;
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    let name = clean(name);
    let mut path = dir.join(format!("{stamp}-{name}"));
    let mut n = 1;
    let mut file = loop {
        match new_private_file(&path) {
            Ok(file) => break file,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && n < 100 => {
                n += 1;
                path = dir.join(format!("{stamp}-{n}-{name}"));
            }
            Err(error) => return Err(FileError::Write(error)),
        }
    };
    io::Write::write_all(&mut file, bytes).map_err(FileError::Write)?;
    prune(dir);
    Ok(path)
}

/// Removes all but the newest [`KEEP`] files; a failure only leaves more.
fn prune(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut files: Vec<(SystemTime, PathBuf)> = entries
        .flatten()
        .filter_map(|entry| {
            let meta = entry.metadata().ok()?;
            meta.is_file()
                .then(|| (meta.modified().unwrap_or(UNIX_EPOCH), entry.path()))
        })
        .collect();
    if files.len() <= KEEP {
        return;
    }
    files.sort_by_key(|(modified, _)| std::cmp::Reverse(*modified));
    for (_, path) in files.into_iter().skip(KEEP) {
        let _ = fs::remove_file(path);
    }
}

#[cfg(unix)]
fn create_private_dir(dir: &Path) -> io::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(dir)?;
    fs::set_permissions(dir, fs::Permissions::from_mode(0o700))
}

#[cfg(not(unix))]
fn create_private_dir(dir: &Path) -> io::Result<()> {
    fs::create_dir_all(dir)
}

#[cfg(unix)]
fn new_private_file(path: &Path) -> io::Result<fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)
}

#[cfg(not(unix))]
fn new_private_file(path: &Path) -> io::Result<fs::File> {
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)
}
