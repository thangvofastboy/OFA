//! Making, renaming, trashing and deleting files and folders from the IDE's
//! tree.
//! Names are relative to the listed checkout and must stay inside it; a
//! name may hold `/` to make the folders it names. Nothing here replaces a
//! file that already exists. Blocking: the tree runs these on the
//! background executor.
use std::path::{Component, Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("Name the file or folder with a path inside the project")]
    InvalidName,
    #[error("{} already exists", .0.display())]
    Exists(PathBuf),
    #[error("{} is a link, which may lead outside the project", .0.display())]
    Linked(PathBuf),
    #[error("Could not {action} {}", path.display())]
    Io {
        action: &'static str,
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("Could not move {} to the trash", path.display())]
    Trash {
        path: PathBuf,
        #[source]
        source: trash::Error,
    },
}

type Result<T> = std::result::Result<T, Error>;

/// What the tree can do to a path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Change {
    /// Makes `path`, an empty file or a folder.
    Create {
        path: String,
        folder: bool,
    },
    Rename {
        from: String,
        to: String,
    },
    /// Moves `path` to the platform's trash, where it can be restored.
    Trash {
        path: String,
    },
    /// Removes `path` for good.
    Delete {
        path: String,
    },
}

/// `relative` under `root`, if it names something inside it: no absolute
/// path, no `..`, and not the root itself.
fn inside(root: &Path, relative: &str) -> Result<PathBuf> {
    let relative = relative.trim().trim_end_matches('/');
    let path = Path::new(relative);
    let plain = path
        .components()
        .all(|part| matches!(part, Component::Normal(_)));
    if relative.is_empty() || !plain {
        return Err(Error::InvalidName);
    }
    // The name is plain, but a folder on the way may be a link: going
    // through it would make, rename or delete outside the checkout.
    let mut folder = root.to_owned();
    let mut parts = path.components().peekable();
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            break;
        }
        folder.push(part);
        if std::fs::symlink_metadata(&folder).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err(Error::Linked(folder));
        }
    }
    Ok(root.join(path))
}

fn io(action: &'static str, path: &Path) -> impl FnOnce(std::io::Error) -> Error + use<> {
    let path = path.to_owned();
    move |source| Error::Io {
        action,
        path,
        source,
    }
}

/// Makes the folders above `path`.
fn parents(path: &Path) -> Result<()> {
    match path.parent() {
        Some(parent) => std::fs::create_dir_all(parent).map_err(io("make", parent)),
        None => Ok(()),
    }
}

/// Does `change` in the checkout at `root`. Returns the path it made or
/// renamed to, relative to `root`, for the tree to select.
pub(crate) fn apply(root: &Path, change: &Change) -> Result<Option<String>> {
    match change {
        Change::Create { path, folder } => {
            let target = inside(root, path)?;
            if target.exists() {
                return Err(Error::Exists(target));
            }
            if *folder {
                std::fs::create_dir_all(&target).map_err(io("make", &target))?;
            } else {
                parents(&target)?;
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&target)
                    .map_err(io("make", &target))?;
            }
            Ok(Some(path.trim().trim_end_matches('/').to_owned()))
        }
        Change::Rename { from, to } => {
            let source = inside(root, from)?;
            let target = inside(root, to)?;
            // A row the tree still shows may be gone: check before making
            // the target's folders, so nothing empty is left behind.
            std::fs::symlink_metadata(&source).map_err(io("rename", &source))?;
            if target.exists() {
                return Err(Error::Exists(target));
            }
            parents(&target)?;
            std::fs::rename(&source, &target).map_err(io("rename", &source))?;
            Ok(Some(to.trim().trim_end_matches('/').to_owned()))
        }
        Change::Trash { path } => {
            let target = inside(root, path)?;
            trash::delete(&target).map_err(|source| Error::Trash {
                path: target,
                source,
            })?;
            Ok(None)
        }
        Change::Delete { path } => {
            let target = inside(root, path)?;
            let metadata = std::fs::symlink_metadata(&target).map_err(io("delete", &target))?;
            // A link is removed, never what it points at.
            if metadata.is_dir() {
                std::fs::remove_dir_all(&target).map_err(io("delete", &target))?;
            } else {
                std::fs::remove_file(&target).map_err(io("delete", &target))?;
            }
            Ok(None)
        }
    }
}

#[cfg(test)]
mod tests;
