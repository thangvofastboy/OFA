//! Snap leftovers in the user's `~/snap`: app caches, and the data of
//! revisions snapd no longer has installed. Whether a revision is installed
//! is read from where snapd mounts it, never by running snap.

use super::{find::children, table::SnapFind};
use crate::cleanup::system::{under, valid_revision, valid_snap};
use std::{
    ffi::OsStr,
    fs,
    io::ErrorKind,
    path::{Path, PathBuf},
};

/// Where snapd mounts each installed revision, as `DIR/NAME/REV`.
const SNAP_MOUNT_DIRS: [&str; 2] = ["/snap", "/var/lib/snapd/snap"];

/// What `which` finds in `snaps`, the user's snap folder, on the machine
/// whose root is `root`: each path, with `NAME/common` or `NAME/REV` for
/// its row. Entries that are not there are left for the caller to skip.
pub(super) fn find(which: SnapFind, snaps: &Path, root: &Path) -> Vec<(PathBuf, String)> {
    let mut found = Vec::new();
    for app in children(snaps) {
        let Some(name) = file_name(&app).filter(|name| valid_snap(name)) else {
            continue;
        };
        match which {
            SnapFind::Caches => {
                found.push((app.join("common/.cache"), format!("{name}/common")));
                for revision in revisions(&app) {
                    if mounted(root, name, &revision) {
                        found.push((
                            app.join(&revision).join(".cache"),
                            format!("{name}/{revision}"),
                        ));
                    }
                }
            }
            SnapFind::OldRevisions => {
                for revision in revisions(&app) {
                    if unused(root, &app, name, &revision) {
                        found.push((app.join(&revision), format!("{name}/{revision}")));
                    }
                }
            }
        }
    }
    found
}

/// Whether `path`, a revision's folder `~/snap/NAME/REV`, still holds the
/// data of a revision snapd no longer has installed, on the machine whose
/// root is `root`. Anything it cannot tell counts as installed.
pub(in crate::cleanup) fn revision_unused(root: &Path, path: &Path) -> bool {
    let Some(app) = path.parent() else {
        return false;
    };
    match (file_name(app), file_name(path)) {
        (Some(name), Some(revision)) => valid_snap(name) && unused(root, app, name, revision),
        _ => false,
    }
}

/// The last part of `path`, when it is UTF-8.
fn file_name(path: &Path) -> Option<&str> {
    path.file_name()?.to_str()
}

/// The folders in `app` named as a revision; `current` and `common` are not.
fn revisions(app: &Path) -> Vec<String> {
    children(app)
        .into_iter()
        .filter(|path| fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir()))
        .filter_map(|path| file_name(&path).map(str::to_owned))
        .filter(|revision| valid_revision(revision))
        .collect()
}

/// Whether snap `name` is installed, so that its revision `revision` is
/// gone only because snapd removed it, and `revision` is neither mounted
/// nor the one `app/current` points to. A snap without `current` keeps all.
fn unused(root: &Path, app: &Path, name: &str, revision: &str) -> bool {
    let installed = SNAP_MOUNT_DIRS
        .iter()
        .any(|dir| present(&under(root, dir).join(name)));
    let current = fs::read_link(app.join("current")).ok();
    valid_revision(revision)
        && installed
        && !mounted(root, name, revision)
        && current.is_some_and(|current| current.file_name() != Some(OsStr::new(revision)))
}

/// Whether snapd has revision `revision` of `name` mounted.
fn mounted(root: &Path, name: &str, revision: &str) -> bool {
    SNAP_MOUNT_DIRS
        .iter()
        .any(|dir| present(&under(root, dir).join(name).join(revision)))
}

/// Whether `path` is there; one that cannot be looked at counts as there.
fn present(path: &Path) -> bool {
    !matches!(fs::symlink_metadata(path), Err(error) if error.kind() == ErrorKind::NotFound)
}

#[cfg(test)]
mod tests;
