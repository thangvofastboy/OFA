//! The saved host list, a JSON file in the state directory, rewritten whole
//! through a temporary file so a crash never leaves it half written.
use super::{Error, Host, Result};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

const FILE: &str = "ssh-hosts.json";

/// Where the list lives, or `None` when this machine has no state directory.
pub(crate) fn state_path() -> Option<PathBuf> {
    crate::preferences::state_dir().map(|dir| dir.join(FILE))
}

/// The saved hosts, empty when the file does not exist yet.
pub(crate) fn load(path: &Path) -> Result<Vec<Host>> {
    match std::fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(Error::Json),
        Err(source) if source.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(source) => Err(Error::Io {
            action: "read",
            path: path.to_owned(),
            source,
        }),
    }
}

/// Replaces the list at `path` with `hosts`, unless a newer snapshot (a
/// higher `seq`) was already written. `written` holds the `seq` of the last
/// write, and its lock is held through the write, so two saves never
/// interleave and an older list never lands last.
pub(crate) fn save(path: &Path, hosts: &[Host], seq: u64, written: &Mutex<u64>) -> Result<()> {
    let mut last = written
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if seq < *last {
        return Ok(());
    }
    let io = |action, source| Error::Io {
        action,
        path: path.to_owned(),
        source,
    };
    let bytes = serde_json::to_vec_pretty(hosts).map_err(Error::Json)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|source| io("written", source))?;
    }
    let temporary = path.with_extension("json.tmp");
    std::fs::write(&temporary, bytes).map_err(|source| io("written", source))?;
    std::fs::rename(&temporary, path).map_err(|source| io("written", source))?;
    *last = seq;
    Ok(())
}
