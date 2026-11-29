//! One bounded walk over a tree that sizes it and tells how old it is and
//! whether it holds a socket or FIFO. It never follows a link and never
//! enters another device, and counts a file with several hard links once.

use super::CacheSize;
use rustix::{
    fd::AsFd,
    fs::{AtFlags, CWD, StatxAttributes, StatxFlags, statx},
};
use std::{
    collections::HashSet,
    fs::{self, Metadata},
    io::ErrorKind,
    os::unix::fs::{FileTypeExt, MetadataExt},
    path::{Path, PathBuf},
    time::Instant,
};

/// When a walk stops: at `deadline`, or after reading `entries` entries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::cleanup) struct Limits {
    pub(in crate::cleanup) deadline: Instant,
    pub(in crate::cleanup) entries: usize,
}

/// What a walk found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::cleanup) struct Tree {
    /// Bytes on disk, each inode once.
    pub(in crate::cleanup) bytes: u64,
    /// Every entry was read: no limit, unreadable folder, or other device
    /// stopped the walk anywhere.
    pub(in crate::cleanup) complete: bool,
    /// The latest modification or status change of any entry, in seconds
    /// since the epoch; `i64::MIN` when there is none.
    pub(in crate::cleanup) newest: i64,
    /// It holds a socket, FIFO, or device node.
    pub(in crate::cleanup) special: bool,
}

impl Tree {
    pub(in crate::cleanup) fn size(self) -> CacheSize {
        if self.complete {
            CacheSize::Exact(self.bytes)
        } else {
            CacheSize::AtLeast(self.bytes)
        }
    }
}

/// The latest of an entry's modification and status change times. A status
/// change cannot be set back by hand, so an unpacked archive's old mtimes
/// do not make fresh files look old.
pub(super) fn changed(meta: &Metadata) -> i64 {
    meta.mtime().max(meta.ctime())
}

/// The space an entry takes on disk, which for sparse or small files
/// differs from its length.
pub(super) fn disk_bytes(meta: &Metadata) -> u64 {
    meta.blocks().saturating_mul(512)
}

/// Whether `name` under `dir`, or `dir` itself for an empty name, is where
/// something is mounted, which a bind mount on the same device also is.
/// False when the kernel cannot tell (before Linux 5.8, or `statx`
/// blocked); a removal then reads the mount table instead.
pub(in crate::cleanup) fn mount_root(dir: impl AsFd, name: impl rustix::path::Arg) -> bool {
    statx(
        dir,
        name,
        AtFlags::EMPTY_PATH | AtFlags::SYMLINK_NOFOLLOW,
        StatxFlags::empty(),
    )
    .is_ok_and(|found| {
        let mount = StatxAttributes::MOUNT_ROOT;
        found.stx_attributes_mask.contains(mount) && found.stx_attributes.contains(mount)
    })
}

/// Walks every one of `roots` on `device` within `limits`, as one tree: an
/// inode linked from two of them counts once. A root that is not there is
/// skipped.
pub(in crate::cleanup) fn measure<P: AsRef<Path>>(
    roots: impl IntoIterator<Item = P>,
    device: u64,
    limits: Limits,
    cancelled: &impl Fn() -> bool,
) -> Tree {
    let mut walk = Walk {
        device,
        limits,
        read: 0,
        seen: HashSet::new(),
        stack: Vec::new(),
        tree: Tree {
            bytes: 0,
            complete: true,
            newest: i64::MIN,
            special: false,
        },
    };
    for root in roots {
        let root = root.as_ref();
        match fs::symlink_metadata(root) {
            Ok(meta) => {
                if !walk.visit(&meta, root.to_path_buf(), true) {
                    return walk.tree;
                }
            }
            Err(error) if error.kind() == ErrorKind::NotFound => {}
            Err(_) => walk.tree.complete = false,
        }
    }
    while let Some(dir) = walk.stack.pop() {
        if cancelled() || Instant::now() >= limits.deadline {
            walk.tree.complete = false;
            break;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            walk.tree.complete = false;
            continue;
        };
        for entry in entries {
            // `DirEntry::metadata` does not follow links.
            let Ok((meta, path)) = entry.and_then(|entry| Ok((entry.metadata()?, entry.path())))
            else {
                walk.tree.complete = false;
                continue;
            };
            if !walk.visit(&meta, path, false) {
                return walk.tree;
            }
        }
    }
    walk.tree
}

struct Walk {
    device: u64,
    limits: Limits,
    read: usize,
    /// Inodes with more than one link already counted.
    seen: HashSet<(u64, u64)>,
    stack: Vec<PathBuf>,
    tree: Tree,
}

impl Walk {
    /// Counts one entry and queues it when it is a folder; false once the
    /// entry budget is spent. A root folder's own blocks are not counted,
    /// so an empty one sizes as nothing.
    fn visit(&mut self, meta: &Metadata, path: PathBuf, root: bool) -> bool {
        self.read += 1;
        if self.read > self.limits.entries {
            self.tree.complete = false;
            return false;
        }
        // A mount inside the tree, even a bind mount from the same device:
        // neither counted nor entered, as removing it leaves it alone.
        if meta.dev() != self.device || (!root && meta.is_dir() && mount_root(CWD, path.as_path()))
        {
            self.tree.complete = false;
            return true;
        }
        self.tree.newest = self.tree.newest.max(changed(meta));
        let kind = meta.file_type();
        if kind.is_socket() || kind.is_fifo() || kind.is_block_device() || kind.is_char_device() {
            self.tree.special = true;
        }
        let counted =
            kind.is_dir() || meta.nlink() < 2 || self.seen.insert((meta.dev(), meta.ino()));
        if counted && !(root && kind.is_dir()) {
            self.tree.bytes = self.tree.bytes.saturating_add(disk_bytes(meta));
        }
        if kind.is_dir() {
            self.stack.push(path);
        }
        true
    }
}
