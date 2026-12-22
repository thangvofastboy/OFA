//! The bounded walk of the home folder for project build artifacts. It
//! never follows a link, never leaves the home folder's device, and never
//! enters a hidden folder, `node_modules`, a virtual environment, or a
//! folder the caller skips. An artifact is recorded, never entered.

use crate::cleanup::{
    Error, Kind, Result,
    caches::kind_of,
    home::mounts::{MOUNTINFO, read_mountinfo, unescape},
};
use std::{
    ffi::OsStr,
    fs, io,
    os::unix::{ffi::OsStrExt, fs::MetadataExt},
    path::{Path, PathBuf},
    time::Instant,
};

/// `statfs` magic numbers of file systems the walk stays off.
const NFS: u32 = 0x6969;
const SMB2: u32 = 0xFE53_4D42;
const CIFS: u32 = 0xFF53_4D42;
/// FUSE and `fuseblk` share it; only the mount table tells them apart.
const FUSE: u32 = 0x6573_5546;
/// Files whose presence makes a folder a Python environment by another
/// name, whose own caches would flood the found budget.
const ENVIRONMENT_MARKERS: &[&str] = &["conda-meta", "pyvenv.cfg"];

/// How far and how long the walk may go.
#[derive(Clone, Copy, Debug)]
pub(super) struct Limits {
    pub(super) deadline: Instant,
    /// The deepest folder entered, counted from the home folder.
    pub(super) depth: usize,
    /// The most folders read.
    pub(super) directories: usize,
    /// The most artifacts recorded.
    pub(super) found: usize,
}

/// What the walk found, and whether a limit stopped it.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Walked {
    pub(super) found: Vec<(PathBuf, Kind)>,
    pub(super) incomplete: bool,
}

/// The walk's running state.
struct State<'a> {
    device: u64,
    limits: Limits,
    skip: &'a [PathBuf],
    walked: Walked,
}

impl State<'_> {
    /// Looks at `entry`, a child of `parent` at `depth`: records it when it
    /// is an artifact, and hands it back when it is to be entered.
    fn visit(&mut self, parent: &Path, entry: &fs::DirEntry, depth: usize) -> Option<PathBuf> {
        // `DirEntry::file_type` and `DirEntry::metadata` do not follow links.
        if !entry.file_type().is_ok_and(|kind| kind.is_dir()) {
            return None;
        }
        let meta = entry.metadata().ok()?;
        let name = entry.file_name();
        let name = name.to_str()?;
        let path = parent.join(name);
        if meta.dev() != self.device || self.skip.contains(&path) {
            return None;
        }
        if let Some(kind) = kind_of(parent, name) {
            self.walked.found.push((path, kind));
            return None;
        }
        let environment = ENVIRONMENT_MARKERS
            .iter()
            .any(|marker| fs::symlink_metadata(path.join(marker)).is_ok());
        if name.starts_with('.') || name == "node_modules" || environment {
            return None;
        }
        if depth > self.limits.depth {
            self.walked.incomplete = true;
            return None;
        }
        Some(path)
    }

    /// Whether the found budget is spent, which makes the walk incomplete.
    fn full(&mut self) -> bool {
        let full = self.walked.found.len() >= self.limits.found;
        self.walked.incomplete |= full;
        full
    }
}

/// Every artifact under `home`, which must be canonical, so every path
/// found is canonical too: the walk joins only names it read. Folders in
/// `skip`, canonical too, are never entered or offered. `progress` hears
/// `(done, total)` before each of the home folder's own folders.
pub(super) fn walk(
    home: &Path,
    skip: &[PathBuf],
    limits: Limits,
    cancelled: &impl Fn() -> bool,
    progress: &mut impl FnMut(usize, usize),
) -> Result<Walked> {
    let read_error = |source| Error::Read {
        path: home.to_path_buf(),
        source,
    };
    let device = fs::symlink_metadata(home).map_err(read_error)?.dev();
    if skip.iter().any(|skipped| skipped == home) {
        return Ok(Walked::default());
    }
    let mut top: Vec<fs::DirEntry> = fs::read_dir(home)
        .map_err(read_error)?
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .take(limits.directories)
        .collect();
    top.sort_by_key(fs::DirEntry::file_name);
    let mut state = State {
        device,
        limits,
        skip,
        walked: Walked::default(),
    };
    let mut read = 1;
    for (done, entry) in top.iter().enumerate() {
        progress(done, top.len());
        let mut stack: Vec<(PathBuf, usize)> = state
            .visit(home, entry, 1)
            .map(|path| (path, 1))
            .into_iter()
            .collect();
        if state.full() {
            break;
        }
        while let Some((dir, depth)) = stack.pop() {
            if cancelled() {
                return Err(Error::Cancelled);
            }
            if read >= limits.directories || Instant::now() >= limits.deadline {
                state.walked.incomplete = true;
                return Ok(state.walked);
            }
            read += 1;
            // A folder the user cannot read holds nothing to offer.
            let Ok(entries) = fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                if let Some(path) = state.visit(&dir, &entry, depth + 1) {
                    stack.push((path, depth + 1));
                }
                if state.full() {
                    return Ok(state.walked);
                }
            }
        }
    }
    if cancelled() {
        return Err(Error::Cancelled);
    }
    Ok(state.walked)
}

/// Whether the home folder is on a network file system; an error when its
/// file system could not be told. Either way the caller does not walk it.
pub(super) fn network_home(home: &Path) -> io::Result<bool> {
    let stat = rustix::fs::statfs(home)?;
    // `f_type`'s width differs between targets; every magic fits in 32 bits.
    Ok(network(stat.f_type as u32, home, || {
        read_mountinfo(MOUNTINFO).ok()
    }))
}

/// [`network_home`] for the file system magic `kind`; `mountinfo` is read
/// only for FUSE, to tell a local `fuseblk` disk from the rest.
pub(super) fn network(kind: u32, home: &Path, mountinfo: impl FnOnce() -> Option<Vec<u8>>) -> bool {
    match kind {
        FUSE => mountinfo()
            .and_then(|table| mount_type(&table, home))
            .is_none_or(|kind| kind != b"fuseblk"),
        NFS | SMB2 | CIFS => true,
        _ => false,
    }
}

/// The file system type of the mount `path` is on, by the `mountinfo` table:
/// the last of the longest mount points holding it.
pub(super) fn mount_type(table: &[u8], path: &Path) -> Option<Vec<u8>> {
    table
        .split(|byte| *byte == b'\n')
        .filter_map(|line| {
            let fields: Vec<&[u8]> = line.split(|byte| *byte == b' ').collect();
            let point = unescape(fields.get(4)?);
            // Optional fields follow the sixth, up to a lone `-`.
            let dash = 6 + fields.iter().skip(6).position(|field| *field == b"-")?;
            let kind = fields.get(dash + 1)?;
            path.starts_with(Path::new(OsStr::from_bytes(&point)))
                .then(|| (point.len(), kind.to_vec()))
        })
        .max_by_key(|(length, _)| *length)
        .map(|(_, kind)| kind)
}
