//! Removing a home entry through file descriptors, never through its path
//! again once its root is open. The root is opened from `/` one folder at a
//! time without following a link and must still be the scanned folder; so
//! must the entry under it. From there each folder is opened relative to
//! its parent with `O_NOFOLLOW`, checked to be what was just looked at, and
//! emptied with `unlinkat` relative to it. A folder swapped for a link part
//! way through is refused, never followed, so nothing outside the tree goes.
//! A child on another device or a mount point is left alone, with the
//! folders that hold it, and the entry is reported as not wholly removed.

use super::{Changed, Reason};
use crate::cleanup::home::{Entry, FileId, MAX_TEMP_ENTRIES, Scope, cutoff};
use rustix::{
    fd::{AsFd, BorrowedFd, OwnedFd},
    fs::{
        AtFlags, CWD, Dir, FileType, Mode, OFlags, Stat, StatxAttributes, StatxFlags, fstat,
        openat, statat, statx, unlinkat,
    },
    io::Errno,
};
use std::{
    collections::HashSet,
    ffi::{CStr, CString, OsStr},
    io::{self, Read},
    os::unix::ffi::OsStrExt,
    path::{Component, Path, PathBuf},
    sync::atomic::{AtomicBool, Ordering},
    time::SystemTime,
};

/// The most folders held open at once, one per level; a deeper tree is
/// refused part way rather than running out of descriptors.
const MAX_DEPTH: usize = 128;
const DIRECTORY: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);
/// The Trash's parts, emptied in this order and themselves kept.
const TRASH: [&CStr; 3] = [c"files", c"info", c"expunged"];
const MOUNTINFO: &str = "/proc/self/mountinfo";
/// The most of the mount table read; a longer one is not trusted.
const MAX_MOUNTINFO: u64 = 4 << 20;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    // keep-sorted start
    #[error("deleted part of {}, then stopped when cancelled", path.display())]
    Cancelled { path: PathBuf },
    #[error("{} holds folders nested more than {MAX_DEPTH} deep", path.display())]
    Deep { path: PathBuf },
    #[error("could not delete {}", path.display())]
    Delete {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("deleted what {} held but what is mounted in it or on another device", path.display())]
    Kept { path: PathBuf },
    #[error("deleted what {} held, but not the folder itself", path.display())]
    Partial {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("could not read {}", path.display())]
    Read {
        path: PathBuf,
        #[source]
        source: io::Error,
    },
    #[error("deleted part of {}, then stopped: {}", path.display(), why(*changed))]
    Stopped { changed: Changed, path: PathBuf },
    // keep-sorted end
}

/// What a removal that changed part way through says stopped it.
fn why(changed: Changed) -> &'static str {
    match changed {
        Changed::Link => "a folder in it became a link",
        Changed::Moved => "a folder in it was swapped",
        Changed::NotOld => "something in it changed within the last week",
        Changed::Owner => "something in it belongs to another user",
        Changed::Special => "it holds a socket, FIFO, or device",
        Changed::TooMany => "it holds too much to check",
        _ => "it changed",
    }
}

/// Remove `entry` as the user this app runs as, checking it again first.
/// `cancelled` stops it between files.
pub(super) fn remove(entry: &Entry, cancelled: &AtomicBool) -> Result<(), Reason> {
    // Without the kernel marking mount points, refuse any entry holding one.
    let marks = kernel_marks_mounts();
    if !marks {
        refuse_mounts(&entry.path, read_mountinfo())?;
    }
    remove_with(
        entry,
        Checks {
            cancelled,
            entries: MAX_TEMP_ENTRIES,
            mounted: &mut |dir: BorrowedFd<'_>| marks && mount_root_or_unknown(dir),
            now: SystemTime::now(),
            owner: rustix::process::geteuid().as_raw(),
        },
        &mut |_| {},
    )
}

/// What a removal checks against, apart from the entry.
pub(in crate::cleanup) struct Checks<'a, M> {
    pub(in crate::cleanup) cancelled: &'a AtomicBool,
    /// The most entries a temp tree may hold; more could not be proven old.
    pub(in crate::cleanup) entries: usize,
    /// Whether the folder open at a descriptor is a mount point.
    pub(in crate::cleanup) mounted: &'a mut M,
    pub(in crate::cleanup) now: SystemTime,
    /// The user every temp file must belong to.
    pub(in crate::cleanup) owner: u32,
}

/// [`remove`] with `checks`. `between` hears each child's name after it
/// was checked and before it is opened or deleted.
pub(in crate::cleanup) fn remove_with<M: FnMut(BorrowedFd<'_>) -> bool>(
    entry: &Entry,
    checks: Checks<'_, M>,
    between: &mut impl FnMut(&OsStr),
) -> Result<(), Reason> {
    let relative = entry
        .path
        .strip_prefix(&entry.root)
        .map_err(|_| Reason::Changed(Changed::Moved))?;
    let mut names = Vec::new();
    for component in relative.components() {
        let Component::Normal(name) = component else {
            return Err(Reason::Changed(Changed::Moved));
        };
        names.push(c_name(name)?);
    }
    let Some(name) = names.pop() else {
        return Err(Reason::Changed(Changed::Moved));
    };
    let root = open_root(&entry.root)?;
    if id(&stat_fd(&root, &entry.root)?) != entry.root_id {
        return Err(Reason::Changed(Changed::Moved));
    }
    let mut parent = root;
    for name in &names {
        parent = match openat(&parent, name.as_c_str(), DIRECTORY, Mode::empty()) {
            Ok(child) => child,
            Err(Errno::NOENT) => return Err(Reason::Changed(Changed::Gone)),
            Err(Errno::LOOP | Errno::NOTDIR) => return Err(Reason::Changed(Changed::Moved)),
            Err(errno) => return Err(read(&entry.path, errno)),
        };
    }
    let stat = match statat(&parent, name.as_c_str(), AtFlags::SYMLINK_NOFOLLOW) {
        Ok(stat) => stat,
        Err(Errno::NOENT) => return Err(Reason::Changed(Changed::Gone)),
        Err(errno) => return Err(read(&entry.path, errno)),
    };
    if file_type(&stat) == FileType::Symlink {
        return Err(Reason::Changed(Changed::Link));
    }
    if id(&stat) != entry.id {
        return Err(Reason::Changed(Changed::Moved));
    }
    let rules = Rules {
        cutoff: cutoff(checks.now),
        owner: checks.owner,
    };
    let mut walk = Walk {
        between,
        cancelled: checks.cancelled,
        deleted: false,
        device: entry.root_id.dev,
        entries: checks.entries,
        mounted: checks.mounted,
        path: &entry.path,
        rules: (entry.scope == Scope::Temp).then_some(rules),
        unlinked: HashSet::new(),
    };
    let target = Target {
        name: &name,
        parent: parent.as_fd(),
        stat: &stat,
    };
    let result = walk.remove(entry.scope, target, rules);
    match result {
        Err(Reason::Changed(changed)) if walk.deleted => Err(Reason::Failed(
            Error::Stopped {
                changed,
                path: entry.path.clone(),
            }
            .into(),
        )),
        result => result,
    }
}

/// The entry as found under its parent's descriptor.
#[derive(Clone, Copy)]
struct Target<'a> {
    name: &'a CStr,
    parent: BorrowedFd<'a>,
    stat: &'a Stat,
}

/// What a temp entry must still be throughout, and what an old file must
/// be to go.
#[derive(Clone, Copy)]
pub(in crate::cleanup) struct Rules {
    /// Every change must be before this, in seconds since the epoch.
    pub(in crate::cleanup) cutoff: i64,
    pub(in crate::cleanup) owner: u32,
}

impl Rules {
    /// Checks `stat`. For another link to a file this walk already checked
    /// and unlinked, `relinked`, the status change time is the unlink's own,
    /// so only the modification time must be old; a fresh file reusing the
    /// inode has a new one.
    pub(in crate::cleanup) fn check(self, stat: &Stat, relinked: bool) -> Result<(), Reason> {
        if stat.st_uid != self.owner {
            return Err(Reason::Changed(Changed::Owner));
        }
        if matches!(
            file_type(stat),
            FileType::Socket | FileType::Fifo | FileType::CharacterDevice | FileType::BlockDevice
        ) {
            return Err(Reason::Changed(Changed::Special));
        }
        let time = if relinked {
            stat.st_mtime
        } else {
            changed(stat)
        };
        if time >= self.cutoff {
            return Err(Reason::Changed(Changed::NotOld));
        }
        Ok(())
    }
}

/// Whether a walk only checks, or deletes as it goes.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pass {
    Check,
    Remove,
}

struct Walk<'a, B, M> {
    between: &'a mut B,
    cancelled: &'a AtomicBool,
    /// Something was deleted already, so a refusal now is part way.
    deleted: bool,
    /// The most entries a temp tree may hold.
    entries: usize,
    /// The root's device, which everything removed is on.
    device: u64,
    mounted: &'a mut M,
    /// The entry's path, for what an error says.
    path: &'a Path,
    /// For a temp entry, what every file in it must still be.
    rules: Option<Rules>,
    /// Files with other links that this walk unlinked; unlinking one bumps
    /// the status change time its other links share.
    unlinked: HashSet<FileId>,
}

/// One open folder of a walk.
struct Level {
    dir: Dir,
    /// Something in it stays, so it stays too.
    kept: bool,
    /// Its name in the folder above; `None` for the folder emptied.
    name: Option<CString>,
}

impl<B: FnMut(&OsStr), M: FnMut(BorrowedFd<'_>) -> bool> Walk<'_, B, M> {
    fn remove(&mut self, scope: Scope, target: Target<'_>, rules: Rules) -> Result<(), Reason> {
        match scope {
            Scope::OldFiles => {
                let dir = self.open_entry(target)?;
                self.old_files(&dir, rules)
            }
            Scope::Temp => {
                rules.check(target.stat, false)?;
                if file_type(target.stat) == FileType::Directory {
                    let dir = self.open_entry(target)?;
                    self.clear(dir, Pass::Check)?;
                }
                self.remove_entry(target)
            }
            Scope::Trash => {
                let trash = self.open_entry(target)?;
                let mut kept = false;
                for part in TRASH {
                    // A link or a file there is nothing to empty.
                    let dir = match openat(&trash, part, DIRECTORY, Mode::empty()) {
                        Ok(dir) => dir,
                        Err(Errno::NOENT | Errno::LOOP | Errno::NOTDIR) => continue,
                        Err(errno) => return Err(read(&self.path.join(os(part)), errno)),
                    };
                    if stat_fd(&dir, self.path)?.st_dev != self.device
                        || (self.mounted)(dir.as_fd())
                    {
                        kept = true;
                        continue;
                    }
                    kept |= self.clear(dir, Pass::Remove)?;
                }
                if kept { Err(self.kept()) } else { Ok(()) }
            }
            Scope::Whole => self.remove_entry(target),
        }
    }

    /// The entry's folder, opened under its parent, checked to be the one
    /// looked at, and not a mount point.
    fn open_entry(&mut self, target: Target<'_>) -> Result<OwnedFd, Reason> {
        let dir = match openat(target.parent, target.name, DIRECTORY, Mode::empty()) {
            Ok(dir) => dir,
            Err(Errno::NOENT) => return Err(Reason::Changed(Changed::Gone)),
            Err(Errno::LOOP | Errno::NOTDIR) => return Err(Reason::Changed(Changed::Link)),
            Err(errno) => return Err(read(self.path, errno)),
        };
        if id(&stat_fd(&dir, self.path)?) != id(target.stat) {
            return Err(Reason::Changed(Changed::Moved));
        }
        if (self.mounted)(dir.as_fd()) {
            return Err(Reason::Changed(Changed::Mounted));
        }
        Ok(dir)
    }

    /// Deletes the entry: a folder after emptying it, unless it keeps
    /// something mounted or on another device.
    fn remove_entry(&mut self, target: Target<'_>) -> Result<(), Reason> {
        if file_type(target.stat) != FileType::Directory {
            return match unlinkat(target.parent, target.name, AtFlags::empty()) {
                Ok(()) | Err(Errno::NOENT) => Ok(()),
                Err(errno) => Err(delete(self.path, errno)),
            };
        }
        let dir = self.open_entry(target)?;
        if self.clear(dir, Pass::Remove)? {
            return Err(self.kept());
        }
        match unlinkat(target.parent, target.name, AtFlags::REMOVEDIR) {
            Ok(()) | Err(Errno::NOENT) => Ok(()),
            Err(errno) => Err(Reason::Failed(
                Error::Partial {
                    path: self.path.to_path_buf(),
                    source: errno.into(),
                }
                .into(),
            )),
        }
    }

    /// Walks everything in `top`, deleting it unless only checking, and
    /// tells whether something mounted or on another device was kept. Each
    /// child is looked at with `fstatat` on its folder's descriptor,
    /// checked against the rules, and a folder is opened without following
    /// a link and must be what was looked at; otherwise the walk stops.
    fn clear(&mut self, top: OwnedFd, pass: Pass) -> Result<bool, Reason> {
        let mut stack = vec![Level {
            dir: Dir::new(top).map_err(|errno| read(self.path, errno))?,
            kept: false,
            name: None,
        }];
        let mut seen = 0usize;
        while let Some(level) = stack.last_mut() {
            if self.cancelled.load(Ordering::Relaxed) {
                return Err(self.cancel());
            }
            let Some(read_entry) = level.dir.read() else {
                let Some(Level { kept, name, .. }) = stack.pop() else {
                    break;
                };
                let (Some(name), Some(parent)) = (name, stack.last_mut()) else {
                    return Ok(kept);
                };
                if kept {
                    parent.kept = true;
                } else if pass == Pass::Remove {
                    let fd = dir_fd(&parent.dir, self.path)?;
                    match unlinkat(fd, name.as_c_str(), AtFlags::REMOVEDIR) {
                        Ok(()) => self.deleted = true,
                        Err(Errno::NOENT) => {}
                        Err(errno) => {
                            return Err(delete(&self.at(&stack, Some(&name)), errno));
                        }
                    }
                }
                continue;
            };
            let entry = match read_entry {
                Ok(entry) => entry,
                Err(errno) => return Err(read(&self.at(&stack, None), errno)),
            };
            let name = entry.file_name();
            if name == c"." || name == c".." {
                continue;
            }
            seen += 1;
            // A temp tree too large to read in full could not be proven old.
            if self.rules.is_some() && seen > self.entries {
                return Err(Reason::Changed(Changed::TooMany));
            }
            let fd = dir_fd(&level.dir, self.path)?;
            let stat = match statat(fd, name, AtFlags::SYMLINK_NOFOLLOW) {
                Ok(stat) => stat,
                Err(Errno::NOENT) => continue,
                Err(errno) => return Err(read(&self.at(&stack, Some(name)), errno)),
            };
            if stat.st_dev != self.device {
                level.kept = true;
                continue;
            }
            let relinked = pass == Pass::Remove && self.unlinked.contains(&id(&stat));
            if let Some(rules) = self.rules {
                rules.check(&stat, relinked)?;
            }
            (self.between)(OsStr::from_bytes(name.to_bytes()));
            if file_type(&stat) != FileType::Directory {
                if pass == Pass::Remove {
                    match unlinkat(fd, name, AtFlags::empty()) {
                        Ok(()) => self.deleted = true,
                        Err(Errno::NOENT) => {}
                        Err(errno) => return Err(delete(&self.at(&stack, Some(name)), errno)),
                    }
                    if stat.st_nlink > 1 {
                        self.unlinked.insert(id(&stat));
                    }
                }
                continue;
            }
            let child = match openat(fd, name, DIRECTORY, Mode::empty()) {
                Ok(child) => child,
                Err(Errno::NOENT) => continue,
                // Swapped for a link or a file since it was looked at.
                Err(Errno::LOOP | Errno::NOTDIR) => return Err(Reason::Changed(Changed::Link)),
                Err(errno) => return Err(read(&self.at(&stack, Some(name)), errno)),
            };
            if id(&stat_fd(&child, self.path)?) != id(&stat) {
                return Err(Reason::Changed(Changed::Moved));
            }
            if (self.mounted)(child.as_fd()) {
                level.kept = true;
                continue;
            }
            let name = name.to_owned();
            if stack.len() >= MAX_DEPTH {
                return Err(Reason::Failed(
                    Error::Deep {
                        path: self.path.to_path_buf(),
                    }
                    .into(),
                ));
            }
            stack.push(Level {
                dir: Dir::new(child).map_err(|errno| read(self.path, errno))?,
                kept: false,
                name: Some(name),
            });
        }
        Ok(false)
    }

    /// Deletes the regular files directly in `dir` that are the owner's,
    /// on the root's device, and older than the cutoff; anything else is
    /// not part of the entry and stays, and so does `dir`.
    fn old_files(&mut self, dir: &OwnedFd, rules: Rules) -> Result<(), Reason> {
        let mut entries = Dir::read_from(dir).map_err(|errno| read(self.path, errno))?;
        while let Some(read_entry) = entries.read() {
            if self.cancelled.load(Ordering::Relaxed) {
                return Err(self.cancel());
            }
            let entry = read_entry.map_err(|errno| read(self.path, errno))?;
            let name = entry.file_name();
            let stat = match statat(dir, name, AtFlags::SYMLINK_NOFOLLOW) {
                Ok(stat) => stat,
                Err(Errno::NOENT) => continue,
                Err(errno) => return Err(read(&self.path.join(os(name)), errno)),
            };
            let old = file_type(&stat) == FileType::RegularFile
                && stat.st_dev == self.device
                && rules.check(&stat, false).is_ok();
            if !old {
                continue;
            }
            (self.between)(os(name));
            match unlinkat(dir, name, AtFlags::empty()) {
                Ok(()) => self.deleted = true,
                Err(Errno::NOENT) => {}
                Err(errno) => return Err(delete(&self.path.join(os(name)), errno)),
            }
        }
        Ok(())
    }

    /// Cancelled: before anything went, the entry is simply skipped.
    fn cancel(&self) -> Reason {
        if !self.deleted {
            return Reason::Cancelled;
        }
        Reason::Failed(
            Error::Cancelled {
                path: self.path.to_path_buf(),
            }
            .into(),
        )
    }

    fn kept(&self) -> Reason {
        Reason::Failed(
            Error::Kept {
                path: self.path.to_path_buf(),
            }
            .into(),
        )
    }

    /// The path of `name` in the deepest open folder, for an error.
    fn at(&self, stack: &[Level], name: Option<&CStr>) -> PathBuf {
        let mut path = self.path.to_path_buf();
        for part in stack
            .iter()
            .filter_map(|level| level.name.as_deref())
            .chain(name)
        {
            path.push(os(part));
        }
        path
    }
}

/// Opens the canonical `root` from `/`, one folder at a time, following no
/// link: a link anywhere means it now resolves elsewhere.
fn open_root(root: &Path) -> Result<OwnedFd, Reason> {
    let mut components = root.components();
    if components.next() != Some(Component::RootDir) {
        return Err(Reason::Changed(Changed::Moved));
    }
    let mut dir = openat(CWD, c"/", DIRECTORY, Mode::empty()).map_err(|errno| read(root, errno))?;
    for component in components {
        let Component::Normal(name) = component else {
            return Err(Reason::Changed(Changed::Moved));
        };
        dir = match openat(&dir, name, DIRECTORY, Mode::empty()) {
            Ok(child) => child,
            Err(Errno::NOENT) => return Err(Reason::Changed(Changed::Gone)),
            Err(Errno::LOOP | Errno::NOTDIR) => return Err(Reason::Changed(Changed::Moved)),
            Err(errno) => return Err(read(root, errno)),
        };
    }
    Ok(dir)
}

/// Whether the kernel tells mount points apart (Linux 5.8 and later, with
/// `statx` allowed); `/` is always one.
fn kernel_marks_mounts() -> bool {
    statx(CWD, c"/", AtFlags::empty(), StatxFlags::empty()).is_ok_and(|found| {
        found
            .stx_attributes_mask
            .contains(StatxAttributes::MOUNT_ROOT)
    })
}

/// Whether the folder open at `dir` is a mount point, on a kernel that marks
/// them; one `statx` cannot look at counts as one.
fn mount_root_or_unknown(dir: BorrowedFd<'_>) -> bool {
    statx(dir, c"", AtFlags::EMPTY_PATH, StatxFlags::empty()).map_or(true, |found| {
        found.stx_attributes.contains(StatxAttributes::MOUNT_ROOT)
    })
}

/// This process's mount table, up to [`MAX_MOUNTINFO`]; a longer one is an
/// error, since a mount past the end could not be seen.
fn read_mountinfo() -> io::Result<Vec<u8>> {
    let mut table = Vec::new();
    std::fs::File::open(MOUNTINFO)?
        .take(MAX_MOUNTINFO + 1)
        .read_to_end(&mut table)?;
    if table.len() as u64 > MAX_MOUNTINFO {
        return Err(io::Error::from(io::ErrorKind::FileTooLarge));
    }
    Ok(table)
}

/// Refuses `path` when the mount table `mountinfo` has a mount point at or
/// under it, or could not be read. A path check is enough here: it only
/// ever refuses.
pub(in crate::cleanup) fn refuse_mounts(
    path: &Path,
    mountinfo: io::Result<Vec<u8>>,
) -> Result<(), Reason> {
    let table = mountinfo.map_err(|source| {
        Reason::Failed(
            Error::Read {
                path: PathBuf::from(MOUNTINFO),
                source,
            }
            .into(),
        )
    })?;
    if mount_points(&table).any(|mount| Path::new(OsStr::from_bytes(&mount)).starts_with(path)) {
        return Err(Reason::Changed(Changed::Mounted));
    }
    Ok(())
}

/// The mount points in a `mountinfo` table, its fifth field with octal
/// escapes such as `\040` decoded.
fn mount_points(table: &[u8]) -> impl Iterator<Item = Vec<u8>> + '_ {
    table
        .split(|&byte| byte == b'\n')
        .filter_map(|line| line.split(|&byte| byte == b' ').nth(4))
        .map(unescape)
}

fn unescape(field: &[u8]) -> Vec<u8> {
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

fn dir_fd<'a>(dir: &'a Dir, path: &Path) -> Result<BorrowedFd<'a>, Reason> {
    dir.fd().map_err(|errno| read(path, errno))
}

fn stat_fd(fd: &OwnedFd, path: &Path) -> Result<Stat, Reason> {
    fstat(fd).map_err(|errno| read(path, errno))
}

fn id(stat: &Stat) -> FileId {
    FileId {
        dev: stat.st_dev,
        ino: stat.st_ino,
    }
}

fn file_type(stat: &Stat) -> FileType {
    FileType::from_raw_mode(stat.st_mode)
}

/// The latest of the modification and status change times; see
/// `home::tree::changed`.
fn changed(stat: &Stat) -> i64 {
    stat.st_mtime.max(stat.st_ctime)
}

fn c_name(name: &OsStr) -> Result<CString, Reason> {
    CString::new(name.as_bytes()).map_err(|_| Reason::Changed(Changed::Moved))
}

fn os(name: &CStr) -> &OsStr {
    OsStr::from_bytes(name.to_bytes())
}

fn read(path: &Path, errno: Errno) -> Reason {
    Reason::Failed(
        Error::Read {
            path: path.to_path_buf(),
            source: errno.into(),
        }
        .into(),
    )
}

fn delete(path: &Path, errno: Errno) -> Reason {
    Reason::Failed(
        Error::Delete {
            path: path.to_path_buf(),
            source: errno.into(),
        }
        .into(),
    )
}
