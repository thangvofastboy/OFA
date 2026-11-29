use super::*;
use crate::cleanup::{
    home::{Entry, FileId, Scope},
    home::{MAX_TEMP_ENTRIES, mount_root},
    remove::{
        Error as RemoveError, HomeChecks, HomeRemoveError, HomeRules, refuse_mounts,
        remove_home_with,
    },
};
use rustix::fd::BorrowedFd;
use std::{
    ffi::OsStr,
    fs::FileTimes,
    os::unix::{
        fs::{PermissionsExt, symlink},
        net::UnixListener,
    },
    sync::atomic::AtomicBool,
    time::{Duration, SystemTime},
};

const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// A private temp directory holding a group root, `root`, and a folder
/// beside it, `outside`, that no removal may reach.
pub(super) struct Tree {
    pub(super) outside: PathBuf,
    pub(super) root: PathBuf,
    _temp: tempfile::TempDir,
}

pub(super) fn tree() -> Tree {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let (root, outside) = (base.join("root"), base.join("outside"));
    touch(&outside, "keep");
    fs::create_dir(&root).unwrap();
    Tree {
        outside,
        root,
        _temp: temp,
    }
}

fn id(path: &Path) -> FileId {
    FileId::from(&fs::symlink_metadata(path).unwrap())
}

/// The entry at `path` under `root`, as a scan just found it.
pub(super) fn entry(root: &Path, path: &Path, scope: Scope) -> Entry {
    Entry {
        id: id(path),
        kind: ItemKind::DevCache,
        name: "test".into(),
        path: path.to_path_buf(),
        root: root.to_path_buf(),
        root_id: id(root),
        scope,
        size: CacheSize::Exact(1),
        ticked: true,
    }
}

/// When everything made now is more than a week old.
pub(super) fn later() -> SystemTime {
    SystemTime::now() + 30 * DAY
}

fn euid() -> u32 {
    rustix::process::geteuid().as_raw()
}

pub(super) fn remove(entry: &Entry, now: SystemTime) -> Result<(), Reason> {
    remove_as(entry, now, euid(), &mut |_| {})
}

/// A removal at `now` for `owner`, with nothing mounted and no cancel.
pub(super) fn remove_as(
    entry: &Entry,
    now: SystemTime,
    owner: u32,
    between: &mut impl FnMut(&OsStr),
) -> Result<(), Reason> {
    let cancelled = AtomicBool::new(false);
    let checks = HomeChecks {
        cancelled: &cancelled,
        entries: MAX_TEMP_ENTRIES,
        mounted: &mut |_: BorrowedFd<'_>| false,
        now,
        owner,
    };
    remove_home_with(entry, checks, between)
}

/// The home removal error `result` failed with.
pub(super) fn failed(result: Result<(), Reason>) -> HomeRemoveError {
    match result {
        Err(Reason::Failed(RemoveError::Home(error))) => error,
        other => panic!("not a home removal failure: {other:?}"),
    }
}

fn changed(result: Result<(), Reason>) -> Changed {
    match result {
        Err(Reason::Changed(changed)) => changed,
        other => panic!("not a change: {other:?}"),
    }
}

/// A tree of folders, files, and a link out to `outside`.
fn filled(dir: &Path, outside: &Path) {
    for path in ["a/b/c/file", "a/file", "top", "d/e/file"] {
        touch(dir, path);
    }
    fs::create_dir_all(dir.join("empty/inner")).unwrap();
    symlink(outside, dir.join("a/out")).unwrap();
    symlink(outside.join("keep"), dir.join("d/keep-link")).unwrap();
}

fn set_modified(path: &Path, time: SystemTime) {
    fs::File::open(path)
        .unwrap()
        .set_times(FileTimes::new().set_modified(time))
        .unwrap();
}

#[test]
fn a_whole_entry_goes_with_its_links_but_never_what_they_point_to() {
    let tree = tree();
    let cache = tree.root.join("cache");
    filled(&cache, &tree.outside);
    remove(&entry(&tree.root, &cache, Scope::Whole), SystemTime::now()).unwrap();
    assert!(!cache.exists());
    assert!(tree.root.is_dir());
    assert!(tree.outside.join("keep").is_file());
}

#[test]
fn a_whole_entry_deeper_under_its_root_or_a_single_file_goes() {
    let tree = tree();
    let deep = tree.root.join("x/y/cache");
    filled(&deep, &tree.outside);
    remove(&entry(&tree.root, &deep, Scope::Whole), SystemTime::now()).unwrap();
    assert!(!deep.exists() && tree.root.join("x/y").is_dir());
    touch(&tree.root, "file");
    let file = tree.root.join("file");
    remove(&entry(&tree.root, &file, Scope::Whole), SystemTime::now()).unwrap();
    assert!(!file.exists());
}

#[test]
fn an_entry_that_is_gone_a_link_or_another_folder_now_is_left_alone() {
    let tree = tree();
    let cache = tree.root.join("cache");
    touch(&cache, "file");
    let scanned = entry(&tree.root, &cache, Scope::Whole);
    // Another folder moved into its place, while the scanned one still
    // exists so its inode cannot be reused.
    fs::rename(&cache, tree.root.join("old")).unwrap();
    touch(&cache, "file");
    assert_eq!(changed(remove(&scanned, later())), Changed::Moved);
    assert!(cache.join("file").exists());
    fs::remove_dir_all(&cache).unwrap();
    symlink(&tree.outside, &cache).unwrap();
    assert_eq!(changed(remove(&scanned, later())), Changed::Link);
    fs::remove_file(&cache).unwrap();
    assert_eq!(changed(remove(&scanned, later())), Changed::Gone);
    assert!(tree.outside.join("keep").is_file());
}

#[test]
fn an_entry_whose_root_moved_or_now_resolves_through_a_link_is_left_alone() {
    let tree = tree();
    let cache = tree.root.join("cache");
    touch(&cache, "file");
    let scanned = entry(&tree.root, &cache, Scope::Whole);
    let base = tree.root.parent().unwrap().to_path_buf();
    fs::rename(&tree.root, base.join("was-root")).unwrap();
    touch(&tree.root, "cache/file");
    assert_eq!(changed(remove(&scanned, later())), Changed::Moved);
    fs::remove_dir_all(&tree.root).unwrap();
    symlink(base.join("was-root"), &tree.root).unwrap();
    assert_eq!(changed(remove(&scanned, later())), Changed::Moved);
    assert!(base.join("was-root/cache/file").exists());
    assert!(tree.root.join("cache/file").exists());
}

#[test]
fn an_entry_not_strictly_under_its_root_is_refused() {
    let tree = tree();
    let cache = tree.root.join("cache");
    touch(&cache, "file");
    let mut at_root = entry(&tree.root, &cache, Scope::Whole);
    at_root.path = tree.root.clone();
    at_root.id = id(&tree.root);
    assert_eq!(changed(remove(&at_root, later())), Changed::Moved);
    let mut outside = entry(&tree.root, &cache, Scope::Whole);
    outside.path = tree.outside.clone();
    outside.id = id(&tree.outside);
    assert_eq!(changed(remove(&outside, later())), Changed::Moved);
    let mut dotted = entry(&tree.root, &cache, Scope::Whole);
    dotted.path = tree.root.join("cache/../cache");
    assert_eq!(changed(remove(&dotted, later())), Changed::Moved);
    assert!(cache.join("file").exists() && tree.outside.join("keep").exists());
}

#[test]
fn an_old_temp_tree_goes_and_so_does_an_old_temp_file() {
    let tree = tree();
    let temp = tree.root.join("build-1");
    filled(&temp, &tree.outside);
    remove(&entry(&tree.root, &temp, Scope::Temp), later()).unwrap();
    assert!(!temp.exists());
    touch(&tree.root, "old.log");
    let file = tree.root.join("old.log");
    remove(&entry(&tree.root, &file, Scope::Temp), later()).unwrap();
    assert!(!file.exists());
    assert!(tree.outside.join("keep").is_file());
}

#[test]
fn a_temp_tree_with_anything_new_in_it_is_refused_whole() {
    let tree = tree();
    let temp = tree.root.join("build-1");
    filled(&temp, &tree.outside);
    // Fresh against a cutoff taken now, at removal.
    assert_eq!(
        changed(remove(
            &entry(&tree.root, &temp, Scope::Temp),
            SystemTime::now()
        )),
        Changed::NotOld
    );
    set_modified(&temp.join("a/b/c/file"), later() + DAY);
    assert_eq!(
        changed(remove(&entry(&tree.root, &temp, Scope::Temp), later())),
        Changed::NotOld
    );
    assert!(temp.join("a/b/c/file").exists() && temp.join("top").exists());
}

#[test]
fn a_temp_tree_of_another_user_is_refused() {
    let tree = tree();
    let temp = tree.root.join("build-1");
    filled(&temp, &tree.outside);
    let scanned = entry(&tree.root, &temp, Scope::Temp);
    let theirs = remove_as(&scanned, later(), euid().wrapping_add(1), &mut |_| {});
    assert_eq!(changed(theirs), Changed::Owner);
    assert!(temp.join("a/b/c/file").exists());
}

#[test]
fn a_temp_tree_holding_a_socket_or_fifo_is_refused() {
    let tree = tree();
    let socket = tree.root.join("s");
    touch(&socket, "a/file");
    let _listener = UnixListener::bind(socket.join("a/sock")).unwrap();
    assert_eq!(
        changed(remove(&entry(&tree.root, &socket, Scope::Temp), later())),
        Changed::Special
    );
    assert!(socket.join("a/file").exists());
    let fifo = tree.root.join("f");
    touch(&fifo, "file");
    rustix::fs::mknodat(
        rustix::fs::CWD,
        fifo.join("pipe"),
        rustix::fs::FileType::Fifo,
        rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
        0,
    )
    .unwrap();
    assert_eq!(
        changed(remove(&entry(&tree.root, &fifo, Scope::Temp), later())),
        Changed::Special
    );
    assert!(fifo.join("file").exists());
}

#[test]
fn old_files_go_alone_and_everything_else_in_the_folder_stays() {
    let tree = tree();
    let dir = tree.root.join("todos");
    for path in ["old-1", "old-2", "new", "sub/old"] {
        touch(&dir, path);
    }
    set_modified(&dir.join("new"), later() + DAY);
    symlink(tree.outside.join("keep"), dir.join("link")).unwrap();
    remove(&entry(&tree.root, &dir, Scope::OldFiles), later()).unwrap();
    assert!(!dir.join("old-1").exists() && !dir.join("old-2").exists());
    for kept in ["new", "sub/old"] {
        assert!(dir.join(kept).exists(), "{kept}");
    }
    assert!(fs::symlink_metadata(dir.join("link")).is_ok());
    assert!(tree.outside.join("keep").is_file());
}

#[test]
fn old_files_of_another_user_stay() {
    let tree = tree();
    let dir = tree.root.join("todos");
    touch(&dir, "old");
    let scanned = entry(&tree.root, &dir, Scope::OldFiles);
    remove_as(&scanned, later(), euid().wrapping_add(1), &mut |_| {}).unwrap();
    assert!(dir.join("old").exists());
}

#[test]
fn the_trash_is_emptied_but_its_folders_and_what_links_point_to_stay() {
    let tree = tree();
    let trash = tree.root.join("Trash");
    filled(&trash.join("files"), &tree.outside);
    touch(&trash, "info/top.trashinfo");
    touch(&trash, "expunged/x/file");
    touch(&trash, "directorysizes");
    remove(&entry(&tree.root, &trash, Scope::Trash), SystemTime::now()).unwrap();
    for part in ["files", "info", "expunged"] {
        assert_eq!(fs::read_dir(trash.join(part)).unwrap().count(), 0, "{part}");
    }
    assert!(trash.join("directorysizes").exists());
    assert!(tree.outside.join("keep").is_file());
}

#[test]
fn a_linked_or_plain_file_trash_part_is_nothing_to_remove() {
    let tree = tree();
    let trash = tree.root.join("Trash");
    touch(&trash, "expunged/x/file");
    symlink(&tree.outside, trash.join("files")).unwrap();
    touch(&trash, "info");
    remove(&entry(&tree.root, &trash, Scope::Trash), SystemTime::now()).unwrap();
    assert!(tree.outside.join("keep").is_file());
    assert!(trash.join("info").is_file());
    assert!(!trash.join("expunged/x").exists());
}

#[test]
fn a_folder_emptied_but_not_removed_is_a_partial_failure() {
    if rustix::process::geteuid().is_root() {
        return;
    }
    let tree = tree();
    let cache = tree.root.join("pip");
    filled(&cache, &tree.outside);
    // Like `/pip` under a root of `/`: the user may empty it, not unlink it.
    fs::set_permissions(&tree.root, fs::Permissions::from_mode(0o555)).unwrap();
    let result = remove(&entry(&tree.root, &cache, Scope::Whole), SystemTime::now());
    fs::set_permissions(&tree.root, fs::Permissions::from_mode(0o700)).unwrap();
    let error = failed(result);
    assert!(
        matches!(&error, HomeRemoveError::Partial { path, .. } if *path == cache),
        "{error:?}"
    );
    assert!(error.to_string().starts_with("deleted what"), "{error}");
    let source = std::error::Error::source(&error).unwrap();
    assert!(source.to_string().contains("ermission"), "{source}");
    assert!(cache.is_dir());
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 0);
}

#[test]
fn a_mount_point_is_told_from_a_plain_folder() {
    let tree = tree();
    let plain = fs::File::open(&tree.root).unwrap();
    assert!(!mount_root(&plain, c""));
    assert!(!mount_root(rustix::fs::CWD, tree.root.as_path()));
    // `/proc` is mounted on every Linux system; only opened, never changed.
    let proc = fs::File::open("/proc").unwrap();
    let kernel_knows = rustix::fs::statx(
        &proc,
        c"",
        rustix::fs::AtFlags::EMPTY_PATH,
        rustix::fs::StatxFlags::empty(),
    )
    .is_ok_and(|found| {
        found
            .stx_attributes_mask
            .contains(rustix::fs::StatxAttributes::MOUNT_ROOT)
    });
    assert_eq!(mount_root(&proc, c""), kernel_knows);
    assert_eq!(mount_root(rustix::fs::CWD, "/proc"), kernel_knows);
}

#[test]
fn a_tree_nested_too_deep_is_refused_part_way_and_nothing_outside_goes() {
    let tree = tree();
    let cache = tree.root.join("cache");
    let deepest = (0..300).fold(cache.clone(), |path, _| path.join("d"));
    fs::create_dir_all(&deepest).unwrap();
    let error = failed(remove(
        &entry(&tree.root, &cache, Scope::Whole),
        SystemTime::now(),
    ));
    assert!(matches!(error, HomeRemoveError::Deep { .. }), "{error:?}");
    assert!(
        error.to_string().contains("nested more than 128"),
        "{error}"
    );
    assert!(deepest.is_dir());
    assert!(tree.outside.join("keep").is_file());
}

/// A removal at `later()` where the folder with `mounted`'s inode is a
/// mount point, stopped once `cancel` is set.
fn remove_mounted(
    entry: &Entry,
    mounted: Option<&Path>,
    cancel: &AtomicBool,
    between: &mut impl FnMut(&OsStr),
) -> Result<(), Reason> {
    let mounted = mounted.map(id);
    let checks = HomeChecks {
        cancelled: cancel,
        entries: MAX_TEMP_ENTRIES,
        mounted: &mut |dir: BorrowedFd<'_>| {
            let stat = rustix::fs::fstat(dir).unwrap();
            mounted
                == Some(FileId {
                    dev: stat.st_dev,
                    ino: stat.st_ino,
                })
        },
        now: later(),
        owner: euid(),
    };
    remove_home_with(entry, checks, between)
}

#[test]
fn a_mount_inside_an_entry_stays_with_the_folders_holding_it() {
    let tree = tree();
    let cache = tree.root.join("cache");
    filled(&cache, &tree.outside);
    touch(&cache, "a/mnt/data");
    let scanned = entry(&tree.root, &cache, Scope::Whole);
    let mount = cache.join("a/mnt");
    let error = failed(remove_mounted(
        &scanned,
        Some(&mount),
        &AtomicBool::new(false),
        &mut |_| {},
    ));
    assert!(
        matches!(&error, HomeRemoveError::Kept { path } if *path == cache),
        "{error:?}"
    );
    assert!(mount.join("data").is_file());
    assert!(!cache.join("a/b").exists() && !cache.join("top").exists());
    assert!(!cache.join("d").exists());
    // Removing the temp entry holding it is reported the same way.
    let temp = tree.root.join("temp");
    touch(&temp, "mnt/data");
    touch(&temp, "other");
    let mount = temp.join("mnt");
    let error = failed(remove_mounted(
        &entry(&tree.root, &temp, Scope::Temp),
        Some(&mount),
        &AtomicBool::new(false),
        &mut |_| {},
    ));
    assert!(matches!(error, HomeRemoveError::Kept { .. }), "{error:?}");
    assert!(mount.join("data").is_file() && !temp.join("other").exists());
}

#[test]
fn an_entry_that_is_itself_a_mount_point_is_refused() {
    let tree = tree();
    for (name, scope) in [
        ("whole", Scope::Whole),
        ("old", Scope::OldFiles),
        ("Trash", Scope::Trash),
    ] {
        let dir = tree.root.join(name);
        touch(&dir, "files/file");
        let result = remove_mounted(
            &entry(&tree.root, &dir, scope),
            Some(&dir),
            &AtomicBool::new(false),
            &mut |_| {},
        );
        assert_eq!(changed(result), Changed::Mounted, "{name}");
        assert!(dir.join("files/file").is_file(), "{name}");
    }
}

#[test]
fn a_mounted_trash_part_is_kept_and_reported() {
    let tree = tree();
    let trash = tree.root.join("Trash");
    touch(&trash, "files/file");
    touch(&trash, "info/file.trashinfo");
    let files = trash.join("files");
    let error = failed(remove_mounted(
        &entry(&tree.root, &trash, Scope::Trash),
        Some(&files),
        &AtomicBool::new(false),
        &mut |_| {},
    ));
    assert!(matches!(error, HomeRemoveError::Kept { .. }), "{error:?}");
    assert!(files.join("file").is_file());
    assert!(!trash.join("info/file.trashinfo").exists());
}

#[test]
fn without_the_kernel_marking_mounts_one_in_the_mount_table_refuses_the_entry() {
    let entry = Path::new("/home/u/.cache/pip");
    let table = |mount: &str| {
        Ok(format!(
            "22 1 0:21 / /proc rw - proc proc rw\n36 22 98:0 / {mount} rw,noatime - ext4 /dev/x rw\n"
        )
        .into_bytes())
    };
    for mount in [
        "/home/u/.cache/pip",
        "/home/u/.cache/pip/http",
        "/home/u/.cache/pip/with\\040space",
    ] {
        assert_eq!(
            changed(refuse_mounts(entry, table(mount))),
            Changed::Mounted,
            "{mount}"
        );
    }
    for mount in ["/home/u/.cache/pipx", "/home/u/.cache", "/home/u/.cache/pi"] {
        assert!(refuse_mounts(entry, table(mount)).is_ok(), "{mount}");
    }
    let spaced = Path::new("/home/u/my cache");
    assert_eq!(
        changed(refuse_mounts(spaced, table("/home/u/my\\040cache/x"))),
        Changed::Mounted
    );
    let unread = refuse_mounts(entry, Err(std::io::ErrorKind::PermissionDenied.into()));
    assert!(matches!(
        failed(unread),
        HomeRemoveError::Read { path, .. } if path == Path::new("/proc/self/mountinfo")
    ),);
}

#[test]
fn hard_links_in_an_old_temp_tree_go_although_unlinking_one_bumps_the_others() {
    use std::os::unix::fs::MetadataExt;
    let tree = tree();
    let temp = tree.root.join("build");
    touch(&temp, "one/file");
    fs::create_dir(temp.join("two")).unwrap();
    fs::hard_link(temp.join("one/file"), temp.join("two/link")).unwrap();
    fs::hard_link(temp.join("one/file"), temp.join("one/link")).unwrap();
    let newest = ["", "one", "two", "one/file"]
        .iter()
        .map(|path| fs::symlink_metadata(temp.join(path)).unwrap().ctime())
        .max()
        .unwrap();
    // A real cutoff just after the tree was made, and an unlink after it.
    let cutoff = Duration::from_secs(u64::try_from(newest + 1).unwrap());
    let now = SystemTime::UNIX_EPOCH + cutoff + crate::cleanup::home::OLD;
    let wait = std::time::Instant::now() + Duration::from_secs(5);
    while SystemTime::now() < SystemTime::UNIX_EPOCH + cutoff + Duration::from_secs(1) {
        assert!(std::time::Instant::now() < wait);
        std::thread::sleep(Duration::from_millis(50));
    }
    remove(&entry(&tree.root, &temp, Scope::Temp), now).unwrap();
    assert!(!temp.exists());
}

#[test]
fn a_temp_tree_holding_more_than_can_be_checked_is_refused_as_too_many() {
    let tree = tree();
    let temp = tree.root.join("many");
    for name in ["a", "b", "c"] {
        touch(&temp, name);
    }
    let cancelled = AtomicBool::new(false);
    let checks = HomeChecks {
        cancelled: &cancelled,
        entries: 2,
        mounted: &mut |_: BorrowedFd<'_>| false,
        now: later(),
        owner: euid(),
    };
    let result = remove_home_with(&entry(&tree.root, &temp, Scope::Temp), checks, &mut |_| {});
    assert_eq!(changed(result), Changed::TooMany);
    assert_eq!(fs::read_dir(&temp).unwrap().count(), 3);
}

#[test]
fn cancelling_stops_between_files_and_says_what_already_went() {
    let tree = tree();
    let cache = tree.root.join("cache");
    for name in ["a", "b", "c"] {
        touch(&cache, name);
    }
    let scanned = entry(&tree.root, &cache, Scope::Whole);
    let cancel = AtomicBool::new(true);
    let before = remove_mounted(&scanned, None, &cancel, &mut |_| {});
    assert!(matches!(before, Err(Reason::Cancelled)), "{before:?}");
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 3);
    let cancel = AtomicBool::new(false);
    // The first file heard still goes; the walk stops before the next.
    let error = failed(remove_mounted(&scanned, None, &cancel, &mut |_| {
        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    }));
    assert!(
        matches!(&error, HomeRemoveError::Cancelled { path } if *path == cache),
        "{error:?}"
    );
    assert_eq!(fs::read_dir(&cache).unwrap().count(), 2);
}

#[test]
fn an_entry_moved_away_before_its_final_rmdir_still_counts_as_removed() {
    let tree = tree();
    let cache = tree.root.join("cache");
    touch(&cache, "only");
    let away = tree.root.join("away");
    let result = remove_as(
        &entry(&tree.root, &cache, Scope::Whole),
        later(),
        euid(),
        &mut |_| fs::rename(&cache, &away).unwrap(),
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(fs::read_dir(&away).unwrap().count(), 0);
}

#[test]
fn another_link_to_an_unlinked_file_is_judged_by_its_owner_kind_and_modification() {
    let tree = tree();
    touch(&tree.root, "file");
    let mut stat = rustix::fs::stat(tree.root.join("file")).unwrap();
    let rules = HomeRules {
        cutoff: stat.st_mtime + 10,
        owner: euid(),
    };
    // Unlinking a link set the status change time after the cutoff.
    stat.st_ctime = rules.cutoff + 5;
    assert!(rules.check(&stat, true).is_ok());
    assert_eq!(changed(rules.check(&stat, false)), Changed::NotOld);
    let mut fresh = stat;
    fresh.st_mtime = rules.cutoff;
    assert_eq!(changed(rules.check(&fresh, true)), Changed::NotOld);
    let mut theirs = stat;
    theirs.st_uid = euid().wrapping_add(1);
    assert_eq!(changed(rules.check(&theirs, true)), Changed::Owner);
    let mut fifo = stat;
    fifo.st_mode = (fifo.st_mode & 0o7777) | 0o010_000;
    assert_eq!(changed(rules.check(&fifo, true)), Changed::Special);
}
