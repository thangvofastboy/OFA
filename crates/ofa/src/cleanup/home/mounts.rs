//! The Trash at the top of each local mount other than the home folder's,
//! found from a mount table, and the reading of that table, which removal
//! also uses to refuse an entry holding a mount.

use std::{
    collections::HashSet,
    ffi::OsStr,
    fs::{self, File},
    io::{self, Read},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
};

/// This process's mount table.
pub(in crate::cleanup) const MOUNTINFO: &str = "/proc/self/mountinfo";
/// The most of a mount table read; a longer one is not trusted.
const MAX_MOUNTINFO: u64 = 4 << 20;
/// The most mounts whose Trash is looked for.
const MAX_MOUNTS: usize = 64;
/// File systems on a local disk, where a file manager keeps a Trash at the
/// top. Network and virtual ones are left out.
const LOCAL_TYPES: [&[u8]; 10] = [
    b"btrfs", b"exfat", b"ext2", b"ext3", b"ext4", b"f2fs", b"fuseblk", b"ntfs3", b"vfat", b"xfs",
];

/// The mount table at `path`, up to [`MAX_MOUNTINFO`]; a longer one is an
/// error, since a mount past the end could not be seen.
pub(in crate::cleanup) fn read_mountinfo(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let mut table = Vec::new();
    File::open(path)?
        .take(MAX_MOUNTINFO + 1)
        .read_to_end(&mut table)?;
    if table.len() as u64 > MAX_MOUNTINFO {
        return Err(io::Error::from(io::ErrorKind::FileTooLarge));
    }
    Ok(table)
}

/// One line of a mount table.
#[derive(Debug, PartialEq, Eq)]
struct Mount<'a> {
    /// The device's `major:minor`.
    device: &'a [u8],
    /// The folder of the file system shown there; a bind mount of a folder
    /// names it.
    root: Vec<u8>,
    point: PathBuf,
    kind: &'a [u8],
}

/// Each well-formed line of `table`: the device, root and mount point
/// fields, then the type after the `-` that ends the optional fields.
fn mounts(table: &[u8]) -> impl Iterator<Item = Mount<'_>> {
    table.split(|&byte| byte == b'\n').filter_map(|line| {
        let fields: Vec<&[u8]> = line.split(|&byte| byte == b' ').collect();
        // Six fields always come before the optional ones.
        let dash = 6 + fields.get(6..)?.iter().position(|field| *field == b"-")?;
        Some(Mount {
            device: fields[2],
            root: unescape(fields[3]),
            point: PathBuf::from(OsStr::from_bytes(&unescape(fields[4]))),
            kind: fields.get(dash + 1)?,
        })
    })
}

/// The mount points of `table` on a local file system, other than the one
/// `home` is on, each file system shown once, at most [`MAX_MOUNTS`]. The
/// home folder's own Trash covers its mount, and that file system shown
/// again elsewhere is skipped with it.
pub(in crate::cleanup) fn others(table: &[u8], home: &Path) -> Vec<PathBuf> {
    let shown = |mount: &Mount<'_>| (mount.device.to_vec(), mount.root.clone());
    let mut seen: HashSet<_> = mounts(table)
        .filter(|mount| home.starts_with(&mount.point))
        .max_by_key(|mount| mount.point.components().count())
        .iter()
        .map(shown)
        .collect();
    mounts(table)
        .filter(|mount| LOCAL_TYPES.contains(&mount.kind))
        .filter(|mount| seen.insert(shown(mount)))
        .map(|mount| mount.point)
        .take(MAX_MOUNTS)
        .collect()
}

/// The Trash folders of user `uid` at the top of `mount` that are there:
/// `.Trash-UID`, and `UID` in a shared `.Trash`.
pub(in crate::cleanup) fn trash_in(mount: &Path, uid: u32) -> Vec<PathBuf> {
    [
        mount.join(format!(".Trash-{uid}")),
        mount.join(".Trash").join(uid.to_string()),
    ]
    .into_iter()
    .filter(|path| fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir()))
    .collect()
}

/// A mount table field with its octal escapes, such as `\040` for a space,
/// decoded.
pub(in crate::cleanup) fn unescape(field: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(field.len());
    let mut rest = field;
    while let Some((&byte, tail)) = rest.split_first() {
        let octal = match tail {
            [a, b, c, ..]
                if byte == b'\\' && [a, b, c].iter().all(|d| (b'0'..=b'7').contains(d)) =>
            {
                Some(((a - b'0') << 6) | ((b - b'0') << 3) | (c - b'0'))
            }
            _ => None,
        };
        match octal {
            Some(decoded) => {
                out.push(decoded);
                rest = &tail[3..];
            }
            None => {
                out.push(byte);
                rest = tail;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
