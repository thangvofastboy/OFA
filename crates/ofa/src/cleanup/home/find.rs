//! The table turned into entries: each source's root resolved and made
//! canonical, its paths found under it, and each entry checked, sized, and
//! ticked or not.

use super::{
    CacheSize, Entry, Error, FileId, Home, OLD, Scope,
    dirs::Dirs,
    mounts,
    procs::{self, Process},
    rustup, snaps,
    table::{Base, Find, HOME_GROUPS, Marker, Source},
    tree::{self, Limits},
};
use std::{
    collections::HashSet,
    ffi::OsString,
    fs,
    io::ErrorKind,
    os::unix::fs::MetadataExt,
    path::{Component, Path, PathBuf},
    time::{Instant, SystemTime, UNIX_EPOCH},
};

/// The most entries one entry's walk reads before its size is a lower bound.
const MAX_ENTRIES: usize = 2_000_000;
/// The most entries one temp tree's walk reads; a tree with more is not
/// offered, since it could not be proven old.
pub(in crate::cleanup) const MAX_TEMP_ENTRIES: usize = 100_000;
/// The most children of one folder looked at, for a `*`, the other app
/// caches, or the temp folder.
const MAX_CHILDREN: usize = 1024;

/// What a temp entry must be when it is offered, and again before it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::cleanup) struct TempRules {
    /// Every entry in the tree changed before this, in seconds since the
    /// epoch.
    pub(in crate::cleanup) cutoff: i64,
    /// The temp folder's device, which the whole tree must be on.
    pub(in crate::cleanup) device: u64,
    /// The user it must belong to.
    pub(in crate::cleanup) owner: u32,
}

/// The size of the temp entry at `path` when `rules` allow it: not a link,
/// the owner's, on the device, and a tree read in full within `limits` that
/// is older than the cutoff throughout and holds no socket, FIFO, or device
/// node. A walk cut short counts as not old.
pub(in crate::cleanup) fn temp_entry(
    path: &Path,
    rules: &TempRules,
    limits: Limits,
    cancelled: &impl Fn() -> bool,
) -> Option<CacheSize> {
    let meta = fs::symlink_metadata(path).ok()?;
    if meta.file_type().is_symlink() || meta.uid() != rules.owner || meta.dev() != rules.device {
        return None;
    }
    let tree = tree::measure([path], rules.device, limits, cancelled);
    (tree.complete && !tree.special && tree.newest < rules.cutoff).then(|| tree.size())
}

/// When a change must have happened before for an entry to be old, in
/// seconds since the epoch. Before the epoch nothing is old.
pub(in crate::cleanup) fn cutoff(now: SystemTime) -> i64 {
    now.checked_sub(OLD)
        .and_then(|then| then.duration_since(UNIX_EPOCH).ok())
        .and_then(|since| i64::try_from(since.as_secs()).ok())
        .unwrap_or(i64::MIN)
}

/// Scans every home group under `dirs`. `progress` hears `(done, total)`
/// before each group; once `cancelled`, the groups left are not scanned.
pub(in crate::cleanup) fn scan_in(
    dirs: &Dirs,
    now: SystemTime,
    deadline: Instant,
    cancelled: &impl Fn() -> bool,
    progress: &mut impl FnMut(usize, usize),
) -> Home {
    let protected = dirs
        .protected()
        .iter()
        .filter_map(|path| fs::canonicalize(path).ok())
        .collect();
    let processes = procs::processes(&dirs.proc, cancelled);
    // What a program works in, and the display's key, stay with all that
    // holds them.
    let kept = dirs
        .xauthority
        .iter()
        .filter_map(|path| fs::canonicalize(path).ok())
        .chain(processes.iter().filter_map(|process| process.cwd.clone()))
        .collect();
    let mut scan = Scan {
        cancelled,
        cutoff: cutoff(now),
        deadline,
        dirs,
        failed: Vec::new(),
        found: Vec::new(),
        home: fs::canonicalize(&dirs.home).unwrap_or_else(|_| dirs.home.clone()),
        incomplete: Vec::new(),
        kept,
        owner: dirs.owner,
        processes,
        protected,
        roots: Vec::new(),
    };
    for (done, group) in HOME_GROUPS.iter().enumerate() {
        if cancelled() {
            break;
        }
        progress(done, HOME_GROUPS.len());
        for source in *group {
            scan.source(source);
        }
    }
    Home {
        failed: scan.failed,
        found: scan.found,
        incomplete: scan.incomplete,
    }
}

struct Scan<'a, C> {
    cancelled: &'a C,
    cutoff: i64,
    deadline: Instant,
    dirs: &'a Dirs,
    failed: Vec<Error>,
    found: Vec<Entry>,
    /// The home folder, canonical when it is there.
    home: PathBuf,
    incomplete: Vec<PathBuf>,
    /// What no entry may be or hold: the display's key and the folders
    /// programs work in.
    kept: Vec<PathBuf>,
    owner: u32,
    processes: Vec<Process>,
    /// The canonical folders no entry may be or hold.
    protected: Vec<PathBuf>,
    roots: Vec<Resolved>,
}

/// A folder made canonical once, by whether it may hold the home folder;
/// `root` is `None` when it is not there, cannot be read, or is refused.
struct Resolved {
    dir: PathBuf,
    may_hold_home: bool,
    root: Option<(PathBuf, FileId)>,
}

impl<C: Fn() -> bool> Scan<'_, C> {
    fn limits(&self) -> Limits {
        Limits {
            deadline: self.deadline,
            entries: MAX_ENTRIES,
        }
    }

    /// `dir` made canonical, with what it is. A folder that is not there
    /// has nothing to offer; one that cannot be read is a failure, and so
    /// is one that is or holds the home folder unless `may_hold_home`: its
    /// children would be the user's own files, such as with
    /// `XDG_CACHE_HOME=$HOME`.
    fn root(&mut self, dir: &Path, may_hold_home: bool) -> Option<(PathBuf, FileId)> {
        if let Some(known) = self
            .roots
            .iter()
            .find(|known| known.dir == dir && known.may_hold_home == may_hold_home)
        {
            return known.root.clone();
        }
        let root = match fs::canonicalize(dir).and_then(|root| {
            let id = FileId::from(&fs::metadata(&root)?);
            Ok((root, id))
        }) {
            Ok((root, _)) if !may_hold_home && self.home.starts_with(&root) => {
                self.failed.push(Error::RootHoldsHome { root });
                None
            }
            Ok(root) => Some(root),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(source) => {
                self.failed.push(Error::Read {
                    path: dir.to_path_buf(),
                    source,
                });
                None
            }
        };
        self.roots.push(Resolved {
            dir: dir.to_path_buf(),
            may_hold_home,
            root: root.clone(),
        });
        root
    }

    fn source(&mut self, source: &Source) {
        let dirs = self.dirs;
        if source.find == Find::MountTrash {
            self.mount_trash(source);
            return;
        }
        let base = dirs.base(source.base);
        // A cache folder named by the environment is the entry itself, so
        // its parent is the root it must stay under.
        let (dir, own) = match source.find {
            Find::Itself => match (base.parent(), base.file_name()) {
                (Some(parent), Some(name)) => (parent, Some(name.to_owned())),
                _ => return,
            },
            _ => (base, None),
        };
        // A cache folder the environment names may sit right in the home
        // folder; it is still never the home folder or holding it.
        let may_hold_home = source.base == Base::Home || source.find == Find::Itself;
        let Some((root, root_id)) = self.root(dir, may_hold_home) else {
            return;
        };
        let candidates = match source.find {
            Find::At(path) => expand(&root, path)
                .into_iter()
                .map(|(path, matched)| {
                    let name = if matched.is_empty() {
                        source.name.to_owned()
                    } else {
                        format!("{} ({})", source.name, matched.join("/"))
                    };
                    (path, name)
                })
                .collect(),
            Find::Itself => own
                .map(|name| (root.join(name), source.name.to_owned()))
                .into_iter()
                .collect(),
            Find::Others => self.others(&root),
            Find::Temp => children(&root)
                .into_iter()
                .map(|path| {
                    let name = path.to_string_lossy().into_owned();
                    (path, name)
                })
                .collect(),
            Find::Snap(which) => snaps::find(which, &root.join("snap"), Path::new("/"))
                .into_iter()
                .map(|(path, matched)| (path, format!("{} ({matched})", source.name)))
                .collect(),
            Find::Toolchains => rustup::unused(&root)
                .into_iter()
                .map(|(path, toolchain)| (path, format!("{} {toolchain}", source.name)))
                .collect(),
            // Handled above: each mount is its own root.
            Find::MountTrash => Vec::new(),
        };
        self.offer(source, &root, root_id, candidates);
    }

    /// The Trash of each local mount other than the home folder's, each
    /// under the mount as its root. A mount table that cannot be read
    /// offers none.
    fn mount_trash(&mut self, source: &Source) {
        let Ok(table) = mounts::read_mountinfo(self.dirs.proc.join("self/mountinfo")) else {
            return;
        };
        for mount in mounts::others(&table, &self.home) {
            // Only a mount with a Trash is resolved, so a mount point the
            // user cannot read is not reported as a failure.
            if mounts::trash_in(&mount, self.owner).is_empty() {
                continue;
            }
            // The root may be `/`, which holds the home folder; an entry
            // holding it is still refused as protected.
            let Some((root, root_id)) = self.root(&mount, true) else {
                continue;
            };
            let name = mount.to_string_lossy().into_owned();
            let candidates = mounts::trash_in(&root, self.owner)
                .into_iter()
                .map(|path| (path, name.clone()))
                .collect();
            self.offer(source, &root, root_id, candidates);
        }
    }

    /// Offers each of `candidates` under `root` that passes the checks, with
    /// its size and whether it starts ticked.
    fn offer(
        &mut self,
        source: &Source,
        root: &Path,
        root_id: FileId,
        candidates: Vec<(PathBuf, String)>,
    ) {
        let ticked = source.ticked && !procs::any_running(source.running, &self.processes);
        let device = root_id.dev;
        for (path, name) in candidates {
            if (self.cancelled)() {
                return;
            }
            let Some(meta) = self.offerable(&path, root, device) else {
                continue;
            };
            // Old files are taken from a folder; a file where the folder
            // belongs is not one.
            if source.scope == Scope::OldFiles && !meta.is_dir() {
                continue;
            }
            let Some(size) = self.size(&path, source.scope, device) else {
                continue;
            };
            match size {
                CacheSize::Exact(0) => continue,
                CacheSize::AtLeast(0) => self.incomplete.push(path.clone()),
                _ => {}
            }
            // A cache folder the environment names may be anywhere, even
            // another user's; only the user's own starts ticked.
            let owned = source.find != Find::Itself || meta.uid() == self.owner;
            self.found.push(Entry {
                id: FileId::from(&meta),
                kind: source.kind,
                name,
                root: root.to_path_buf(),
                root_id,
                scope: source.scope,
                size,
                ticked: ticked && owned && marked(&path, source.marker),
                path,
            });
        }
    }

    /// What `path` is, when it may be offered: there, not a link, on
    /// `device`, resolving to itself strictly under `root`, and neither a
    /// protected or kept path nor holding one.
    fn offerable(&self, path: &Path, root: &Path, device: u64) -> Option<fs::Metadata> {
        let meta = fs::symlink_metadata(path).ok()?;
        if meta.file_type().is_symlink() || meta.dev() != device {
            return None;
        }
        // A link part way down, such as a linked `JetBrains` folder, makes
        // the canonical path differ.
        if !fs::canonicalize(path).is_ok_and(|canonical| canonical == path) {
            return None;
        }
        let holds = |paths: &[PathBuf]| paths.iter().any(|held| held.starts_with(path));
        (path.starts_with(root) && path != root && !holds(&self.protected) && !holds(&self.kept))
            .then_some(meta)
    }

    /// What the entry at `path` frees, or `None` when it is not offered.
    fn size(&self, path: &Path, scope: Scope, device: u64) -> Option<CacheSize> {
        let cancelled = self.cancelled;
        match scope {
            Scope::OldFiles => Some(old_files(
                path,
                device,
                self.cutoff,
                self.limits(),
                cancelled,
            )),
            Scope::Temp => temp_entry(
                path,
                &TempRules {
                    cutoff: self.cutoff,
                    device,
                    owner: self.owner,
                },
                Limits {
                    deadline: self.deadline,
                    entries: MAX_TEMP_ENTRIES,
                },
                cancelled,
            ),
            Scope::Trash => Some(
                tree::measure(
                    ["files", "info", "expunged"].map(|part| path.join(part)),
                    device,
                    self.limits(),
                    cancelled,
                )
                .size(),
            ),
            Scope::OldRevision | Scope::Toolchain | Scope::Whole => {
                Some(tree::measure([path], device, self.limits(), cancelled).size())
            }
        }
    }

    /// The children of the cache folder `root` that no other source names
    /// and that hold no other group's folder or an entry already found.
    fn others(&self, root: &Path) -> Vec<(PathBuf, String)> {
        let mut claimed: HashSet<OsString> = HOME_GROUPS
            .iter()
            .flat_map(|group| group.iter())
            .filter(|source| source.base == Base::Cache)
            .filter_map(|source| match source.find {
                Find::At(path) => path.split('/').next().map(OsString::from),
                Find::Itself
                | Find::MountTrash
                | Find::Others
                | Find::Snap(_)
                | Find::Temp
                | Find::Toolchains => None,
            })
            .collect();
        let dirs = self.dirs;
        let named = dirs
            .protected()
            .into_iter()
            .chain([dirs.go.as_path(), dirs.pip.as_path()])
            .chain(self.found.iter().map(|entry| entry.path.as_path()));
        for path in named {
            for cache in [dirs.cache.as_path(), root] {
                if let Some(Component::Normal(first)) = path
                    .strip_prefix(cache)
                    .ok()
                    .and_then(|rest| rest.components().next())
                {
                    claimed.insert(first.to_owned());
                }
            }
        }
        children(root)
            .into_iter()
            .filter_map(|path| {
                let name = path.file_name()?.to_owned();
                (!claimed.contains(&name)).then(|| (path, name.to_string_lossy().into_owned()))
            })
            .collect()
    }
}

/// Whether the folder at `path` holds what `marker` asks for.
fn marked(path: &Path, marker: Marker) -> bool {
    let has = |name: &&str| fs::symlink_metadata(path.join(name)).is_ok();
    match marker {
        Marker::All(names) => names.iter().all(has),
        Marker::Any(names) => names.iter().any(has),
        Marker::None => true,
    }
}

/// The paths `pattern` names under `root`, with the folder names each `*`
/// matched; a `*` matches only real folders, never a link.
fn expand(root: &Path, pattern: &str) -> Vec<(PathBuf, Vec<String>)> {
    let mut found = vec![(root.to_path_buf(), Vec::new())];
    for part in pattern.split('/') {
        found = found
            .into_iter()
            .flat_map(|(dir, matched)| {
                if part != "*" {
                    return vec![(dir.join(part), matched)];
                }
                children(&dir)
                    .into_iter()
                    .filter(|child| fs::symlink_metadata(child).is_ok_and(|meta| meta.is_dir()))
                    .map(|child| {
                        let mut matched = matched.clone();
                        if let Some(name) = child.file_name() {
                            matched.push(name.to_string_lossy().into_owned());
                        }
                        (child, matched)
                    })
                    .collect()
            })
            .collect();
    }
    found
}

/// The first [`MAX_CHILDREN`] entries in `dir`, sorted; none when it
/// cannot be read.
pub(super) fn children(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut children: Vec<PathBuf> = entries
        .flatten()
        .take(MAX_CHILDREN)
        .map(|entry| entry.path())
        .collect();
    children.sort();
    children
}

/// The regular files directly in `dir` on `device` that last changed
/// before `cutoff`, sized once per inode. Folders, links, and newer files
/// are left out.
fn old_files(
    dir: &Path,
    device: u64,
    cutoff: i64,
    limits: Limits,
    cancelled: &impl Fn() -> bool,
) -> CacheSize {
    let Ok(entries) = fs::read_dir(dir) else {
        return CacheSize::AtLeast(0);
    };
    let mut seen = HashSet::new();
    let mut bytes = 0u64;
    let mut complete = true;
    for (read, entry) in entries.enumerate() {
        if read >= limits.entries || cancelled() || Instant::now() >= limits.deadline {
            complete = false;
            break;
        }
        // `DirEntry::metadata` does not follow links.
        let Ok(meta) = entry.and_then(|entry| entry.metadata()) else {
            complete = false;
            continue;
        };
        if !meta.is_file() || meta.dev() != device || tree::changed(&meta) >= cutoff {
            continue;
        }
        if meta.nlink() > 1 && !seen.insert((meta.dev(), meta.ino())) {
            continue;
        }
        bytes = bytes.saturating_add(tree::disk_bytes(&meta));
    }
    if complete {
        CacheSize::Exact(bytes)
    } else {
        CacheSize::AtLeast(bytes)
    }
}
