//! The mounts that hold given paths, with how much each has free. Shared by
//! the system-load sampler and the cleanup report's before/after space.
//! Reading mounts can block on a dead network mount: never call
//! [`read`] on the UI thread.

use std::path::{Path, PathBuf};

/// One mounted volume and its space at the time it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Mount {
    pub(crate) available: u64,
    /// The file system's name as the OS reports it, such as `ext4`.
    pub(crate) file_system: String,
    pub(crate) mount_point: PathBuf,
    /// The device's name: two mounts of one device share their space.
    pub(crate) name: String,
    pub(crate) total: u64,
}

impl Mount {
    /// Backed by memory, so freeing space here frees RAM and not disk.
    #[cfg_attr(not(test), allow(dead_code))] // the report view reads it
    pub(crate) fn is_memory(&self) -> bool {
        matches!(self.fs_name().as_str(), "tmpfs" | "ramfs")
    }

    /// Snapshots may keep deleted files' blocks, so removing a file can free
    /// less than its size, or nothing.
    #[cfg_attr(not(test), allow(dead_code))] // the report view reads it
    pub(crate) fn may_hold_snapshots(&self) -> bool {
        matches!(self.fs_name().as_str(), "btrfs" | "zfs")
    }

    fn fs_name(&self) -> String {
        self.file_system.to_ascii_lowercase()
    }

    /// Whether `other` is the same space: Btrfs subvolumes and bind mounts
    /// of one block device report one name and size. Only a device path
    /// names one: `tmpfs`, `overlay` and the like repeat across unrelated
    /// mounts.
    fn shares_space_with(&self, other: &Self) -> bool {
        self.mount_point == other.mount_point
            || (self.name.starts_with('/') && self.name == other.name && self.total == other.total)
    }
}

/// The index of the mount point holding `path`: the longest one it lies under.
pub(crate) fn volume_index<'a>(
    path: &Path,
    mounts: impl IntoIterator<Item = &'a Path>,
) -> Option<usize> {
    mounts
        .into_iter()
        .enumerate()
        .filter(|(_, mount)| path.starts_with(mount))
        .max_by_key(|(_, mount)| mount.as_os_str().len())
        .map(|(index, _)| index)
}

/// The mounts of `mounts` that hold `paths`, each space once, in the order
/// the paths first reach them. `/var` on the root volume yields one mount,
/// and so does a subvolume of a device already found: the first path's
/// mount stays.
pub(crate) fn resolve<P: AsRef<Path>>(
    paths: impl IntoIterator<Item = P>,
    mounts: &[Mount],
) -> Vec<Mount> {
    let mut found: Vec<Mount> = Vec::new();
    for path in paths {
        let Some(index) = volume_index(
            path.as_ref(),
            mounts.iter().map(|mount| mount.mount_point.as_path()),
        ) else {
            continue;
        };
        if !found
            .iter()
            .any(|mount| mount.shares_space_with(&mounts[index]))
        {
            found.push(mounts[index].clone());
        }
    }
    found
}

/// The paths whose volumes matter to a cleanup: the root, `/var`, the home
/// directory and `/tmp`.
pub(crate) fn cleanup_paths() -> Vec<PathBuf> {
    let mut paths = vec![PathBuf::from("/"), PathBuf::from("/var")];
    paths.extend(crate::config::home().ok());
    paths.push(PathBuf::from("/tmp"));
    paths
}

/// Every mount, read now. Blocking; empty when the mounts cannot be listed.
fn list() -> Vec<Mount> {
    let Ok(disks) = sysinfo::Disks::new_with_refreshed_list_specifics(
        sysinfo::DiskRefreshKind::nothing().with_storage(),
    ) else {
        return Vec::new();
    };
    disks
        .iter()
        .map(|disk| Mount {
            available: disk.available_space().min(disk.total_space()),
            file_system: disk.file_system().to_string_lossy().into_owned(),
            mount_point: disk.mount_point().to_path_buf(),
            name: disk.name().to_string_lossy().into_owned(),
            total: disk.total_space(),
        })
        .collect()
}

/// The mounts holding `paths`, read now. A path is followed through its
/// links first, as a symlinked home would sit on another volume. Blocking:
/// run off the UI thread.
pub(crate) fn read<P: AsRef<Path>>(paths: impl IntoIterator<Item = P>) -> Vec<Mount> {
    resolve_real(paths, &list())
}

/// [`resolve`] after following each path's links; a path that cannot be
/// resolved is used as given.
pub(crate) fn resolve_real<P: AsRef<Path>>(
    paths: impl IntoIterator<Item = P>,
    mounts: &[Mount],
) -> Vec<Mount> {
    resolve(
        paths.into_iter().map(|path| {
            std::fs::canonicalize(path.as_ref()).unwrap_or_else(|_| path.as_ref().to_path_buf())
        }),
        mounts,
    )
}

#[cfg(test)]
mod tests;
