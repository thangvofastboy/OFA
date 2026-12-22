//! The groups in the user's own folders: dev tool, app, IDE and agent
//! caches, Trash, old temp files, and logs. Linux only: elsewhere the scan
//! finds nothing, so the report holds no entry of theirs.
//!
//! Every group root is resolved once from the environment and made
//! canonical, and becomes the root its entries must stay strictly under.
//! An entry is never a symbolic link, never on another device than its
//! root, and never holds the home folder or another group's root.

#[cfg(target_os = "linux")]
mod dirs;
#[cfg(target_os = "linux")]
mod find;
#[cfg(target_os = "linux")]
pub(in crate::cleanup) mod mounts;
#[cfg(target_os = "linux")]
pub(in crate::cleanup) mod procs;
#[cfg(target_os = "linux")]
pub(in crate::cleanup) mod rustup;
#[cfg(target_os = "linux")]
pub(in crate::cleanup) mod snaps;
#[cfg(target_os = "linux")]
mod table;
#[cfg(target_os = "linux")]
mod tree;

use super::{CacheSize, EntryLine, ItemKind};
use std::{
    path::PathBuf,
    time::{Duration, SystemTime},
};

#[cfg(target_os = "linux")]
pub(super) use {
    dirs::Dirs,
    find::{MAX_TEMP_ENTRIES, cutoff, scan_in},
    table::TOOLCHAINS,
};
#[cfg(all(test, target_os = "linux"))]
pub(super) use {
    find::{TempRules, temp_entry},
    procs::{Process, processes_within, state},
    table::{Find, HOME_GROUPS, Marker, Running},
    tree::{Limits, measure, mount_root},
};

/// The names of the rows whose line says why they start unticked; the
/// table names them, the drawer words them.
pub(crate) const PNPM_STORE: &str = "pnpm store";
pub(crate) const PLAYWRIGHT_BROWSERS: &str = "Playwright browsers";

/// How old every file of a temp tree or a Claude Code file must be.
pub(crate) const OLD: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// How long the home groups may take to scan and size, together.
#[cfg(target_os = "linux")]
const DEADLINE: Duration = Duration::from_secs(90);

/// What removing an entry takes, and what is checked again before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scope {
    /// Only the files directly in the directory that are older than
    /// [`OLD`]; the directory itself stays.
    OldFiles,
    /// A snap revision's data: that snapd still does not mount the
    /// revision is checked again.
    OldRevision,
    /// A `/tmp` entry: its owner, its age and that it holds no socket or
    /// FIFO are checked again.
    Temp,
    /// A Rust toolchain: that it is still neither the default nor an
    /// override is checked again.
    Toolchain,
    /// The Trash: `files/`, then `info/`, then `expunged/`.
    Trash,
    /// The whole directory or file.
    Whole,
}

/// A file or folder as the file system knows it, so a removal can tell
/// it is still the one scanned and not something moved into its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct FileId {
    pub(crate) dev: u64,
    pub(crate) ino: u64,
}

#[cfg(target_os = "linux")]
impl From<&std::fs::Metadata> for FileId {
    fn from(meta: &std::fs::Metadata) -> Self {
        use std::os::unix::fs::MetadataExt;
        Self {
            dev: meta.dev(),
            ino: meta.ino(),
        }
    }
}

/// One thing a home group offers.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only Linux scans the home groups")
)]
pub(crate) struct Entry {
    /// The entry itself when scanned; it is on its root's device.
    pub(crate) id: FileId,
    pub(crate) kind: ItemKind,
    /// What the group shows: a tool's or a cache's name, or the path of a
    /// temp entry; empty for the Trash.
    pub(crate) name: String,
    /// Canonical when scanned.
    pub(crate) path: PathBuf,
    /// The canonical group root it must stay strictly under.
    pub(crate) root: PathBuf,
    pub(crate) root_id: FileId,
    pub(crate) scope: Scope,
    /// Up to what removing it frees: another hard link to a file in it may
    /// sit outside.
    pub(crate) size: CacheSize,
    /// Starts ticked: its table row says so and no program using it runs.
    pub(crate) ticked: bool,
}

impl Entry {
    /// The line the command line shows for it.
    pub(super) fn line(&self) -> EntryLine {
        EntryLine {
            kind: self.kind,
            name: self.name.clone(),
            size: Some(self.size.into()),
        }
    }
}

/// What the home groups found, in the order they are shown.
#[derive(Debug, Default)]
pub(crate) struct Home {
    /// Group roots that are there but could not be read or are refused.
    pub(crate) failed: Vec<Error>,
    pub(crate) found: Vec<Entry>,
    /// Entries offered whose size could not be read at all, so only a
    /// lower bound of nothing is known.
    pub(crate) incomplete: Vec<PathBuf>,
}

#[derive(Debug, thiserror::Error)]
#[cfg_attr(
    not(target_os = "linux"),
    allow(dead_code, reason = "only Linux scans the home groups")
)]
pub enum Error {
    // keep-sorted start
    #[error("HOME is not set to an absolute path")]
    NoHome,
    #[error("could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    /// A group root the environment set to the home folder or above it,
    /// whose children would be the user's own files.
    #[error("{} holds the home folder, so it is not scanned", root.display())]
    RootHoldsHome { root: PathBuf },
    // keep-sorted end
}

/// Scan the home groups of the user this app runs as. `progress` hears
/// `(done, total)` before each group.
#[cfg(target_os = "linux")]
pub(super) fn scan(
    now: SystemTime,
    cancelled: &impl Fn() -> bool,
    mut progress: impl FnMut(usize, usize),
) -> Home {
    match Dirs::from_env(|name| std::env::var_os(name)) {
        Ok(dirs) => scan_in(
            &dirs,
            now,
            std::time::Instant::now() + DEADLINE,
            cancelled,
            &mut progress,
        ),
        Err(error) => Home {
            failed: vec![error],
            ..Home::default()
        },
    }
}

/// Only Linux has home groups.
#[cfg(not(target_os = "linux"))]
pub(super) fn scan(
    _now: SystemTime,
    _cancelled: &impl Fn() -> bool,
    _progress: impl FnMut(usize, usize),
) -> Home {
    Home::default()
}
