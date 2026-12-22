#![allow(clippy::unwrap_used)]
use super::*;
use std::{fs::File, os::unix::fs::PermissionsExt, path::PathBuf};

const SWEEPS: [Part; 4] = [
    Part::RotatedLogs,
    Part::CrashReports,
    Part::Coredumps,
    Part::SnapdCache,
];

fn uid() -> u32 {
    rustix::process::getuid().as_raw()
}

fn hours_ago(hours: u64) -> SystemTime {
    SystemTime::now() - Duration::from_secs(hours * 60 * 60)
}

/// Writes `bytes` bytes at `path` below `root`, last modified at `mtime`.
fn file(root: &Path, path: &str, bytes: usize, mtime: SystemTime) -> PathBuf {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, vec![0; bytes]).unwrap();
    File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(mtime)
        .unwrap();
    path
}

fn chmod(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

/// Every path below `dir`, links included, with its mtime and mode.
fn snapshot(dir: &Path) -> Vec<(PathBuf, SystemTime, u32)> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_owned()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let metadata = fs::symlink_metadata(&path).unwrap();
            if metadata.is_dir() {
                pending.push(path.clone());
            }
            found.push((
                path,
                metadata.modified().unwrap(),
                metadata.permissions().mode(),
            ));
        }
    }
    found.sort();
    found
}

#[test]
fn rotated_names_match_the_find_expression() {
    for name in [
        "syslog.1",
        "dpkg.log.2.gz",
        "x.old",
        "kern.log.12.xz",
        "auth.log.123.zst",
        "boot.log.4.bz2",
        "messages-20261221",
        "messages-20261221.gz",
        // The expressions match the whole path, so an empty NAME counts.
        ".1",
        ".old",
        "-20261221",
    ] {
        assert!(rotated_name(name.as_bytes()), "{name}");
    }
    for name in [
        "mysql-bin.000123",
        "syslog",
        "a.1234",
        "a.1.gz.gz",
        "a.gz",
        "a.1.tar",
        "messages-2026122",
        "messages-20261221.xz",
        "old",
        "a.1x",
        "log.192.168.1.5",
        "log.10.0.0.12.gz",
        "a..1",
    ] {
        assert!(!rotated_name(name.as_bytes()), "{name}");
    }
}

#[test]
fn each_sweep_deletes_only_regular_files_below_its_own_directory() {
    let dir = "/tmp/fixed";
    for part in SWEEPS {
        let args = sweep_find_args(part, dir).unwrap();
        assert_eq!(args.first().map(String::as_str), Some(dir), "{part:?}");
        // `-delete` is the only action, and the last word.
        assert_eq!(args.last().map(String::as_str), Some("-delete"), "{part:?}");
        assert_eq!(args.iter().filter(|arg| *arg == "-delete").count(), 1);
        for action in [
            "-exec", "-execdir", "-ok", "-okdir", "-fprint", "-fprint0", "-fprintf", "-fls", "-L",
            "-H", "-follow", "-prune", "-quit",
        ] {
            assert!(!args.iter().any(|arg| arg == action), "{part:?} {action}");
        }
        assert!(args.windows(2).any(|w| w == ["-type", "f"]), "{part:?}");
        assert!(args.iter().any(|arg| arg == "-xdev"), "{part:?}");
        assert_eq!(
            args.iter().filter(|arg| *arg == "(").count(),
            args.iter().filter(|arg| *arg == ")").count(),
        );
        // Every path the expression names is below `dir`.
        for (at, arg) in args.iter().enumerate().skip(1) {
            if arg.starts_with('/') {
                assert_eq!(args[at - 1], "-path", "{part:?} {arg}");
                assert!(arg.starts_with("/tmp/fixed/"), "{part:?} {arg}");
            }
        }
    }
    let logs = sweep_find_args(Part::RotatedLogs, dir).unwrap();
    assert!(
        logs.windows(3)
            .any(|w| w == ["!", "-path", "/tmp/fixed/journal"])
    );
    assert!(
        logs.windows(3)
            .any(|w| w == ["!", "-path", "/tmp/fixed/journal/*"])
    );
    assert!(logs.windows(2).any(|w| w == ["-maxdepth", "3"]));
    assert!(logs.windows(2).any(|w| w == ["-mmin", "+60"]));
    for part in [Part::CrashReports, Part::Coredumps, Part::SnapdCache] {
        let args = sweep_find_args(part, dir).unwrap();
        assert!(
            args.windows(4)
                .any(|w| w == ["-mindepth", "1", "-maxdepth", "1"])
        );
    }
}

#[test]
fn the_other_parts_are_not_sweeps() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    for part in [Part::AptCache, Part::Packages, Part::Snaps, Part::Journal] {
        assert_eq!(sweep_find_args(part, "/var/log"), None);
        assert_eq!(sweep_dir(part), None);
        assert_eq!(preview(temp.path(), part, uid(), SystemTime::now()), None);
    }
}

#[test]
fn rotated_logs_are_previewed_read_only_as_find_would_match_them() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    let logs = root.join("var/log");
    let old = hours_ago(3);
    file(root, "var/log/syslog.1", 10, old);
    file(root, "var/log/dpkg.log.2.gz", 20, old);
    file(root, "var/log/x.old", 30, old);
    file(root, "var/log/a/b/deep.1", 40, old);
    // Too deep, too new, not rotated, the journal's, or numbered data.
    file(root, "var/log/a/b/c/deeper.1", 1000, old);
    file(root, "var/log/fresh.1", 1000, SystemTime::now());
    file(root, "var/log/syslog", 1000, old);
    file(root, "var/log/journal/x.1", 1000, old);
    file(root, "var/log/journal/m/system@x.journal", 1000, old);
    file(root, "var/log/mysql/mysql-bin.000123", 1000, old);
    // A link is never followed nor counted.
    let target = file(root, "elsewhere/hostname", 1000, old);
    std::os::unix::fs::symlink(&target, logs.join("evil.1")).unwrap();
    std::os::unix::fs::symlink(root.join("elsewhere"), logs.join("linked")).unwrap();
    file(root, "elsewhere/inside.1", 1000, old);

    // Made read-only after setup: the preview must not need to write.
    let mut dirs: Vec<PathBuf> = snapshot(&logs)
        .into_iter()
        .map(|(path, ..)| path)
        .filter(|path| fs::symlink_metadata(path).unwrap().is_dir())
        .collect();
    dirs.push(logs.clone());
    for dir in &dirs {
        chmod(dir, 0o555);
    }
    let before = snapshot(&logs);

    let found = preview(root, Part::RotatedLogs, uid(), SystemTime::now());

    assert_eq!(snapshot(&logs), before);
    for dir in &dirs {
        chmod(dir, 0o755);
    }
    assert_eq!(
        found,
        Some(Entry::Sweep {
            files: 4,
            part: Part::RotatedLogs,
            size: Some(CacheSize::Exact(100)),
        })
    );
}

#[test]
fn an_unreadable_folder_makes_the_size_a_lower_bound() {
    if uid() == 0 {
        return; // Root reads every folder.
    }
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    let old = hours_ago(3);
    file(root, "var/log/syslog.1", 10, old);
    file(root, "var/log/locked/kern.log.1", 1000, old);
    let locked = root.join("var/log/locked");
    chmod(&locked, 0o000);

    let found = preview(root, Part::RotatedLogs, uid(), SystemTime::now());

    chmod(&locked, 0o755);
    assert_eq!(
        found,
        Some(Entry::Sweep {
            files: 1,
            part: Part::RotatedLogs,
            size: Some(CacheSize::AtLeast(10)),
        })
    );
}

#[test]
fn crash_reports_and_core_dumps_are_read_one_level_deep() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    let now = SystemTime::now();
    file(root, "var/crash/a.crash", 1, now);
    file(root, "var/crash/b.upload", 2, now);
    file(root, "var/crash/c.uploaded", 4, now);
    file(root, "var/crash/d.txt", 100, now);
    file(root, "var/crash/sub/e.crash", 100, now);
    let target = file(root, "elsewhere/f", 100, now);
    std::os::unix::fs::symlink(&target, root.join("var/crash/f.crash")).unwrap();
    file(root, "var/lib/systemd/coredump/core.x.123.zst", 8, now);
    file(root, "var/lib/systemd/coredump/core", 100, now);
    file(root, "var/lib/systemd/coredump/notcore.1", 100, now);

    assert_eq!(
        preview(root, Part::CrashReports, uid(), now),
        Some(Entry::Sweep {
            files: 3,
            part: Part::CrashReports,
            size: Some(CacheSize::Exact(7)),
        })
    );
    assert_eq!(
        preview(root, Part::Coredumps, uid(), now),
        Some(Entry::Sweep {
            files: 1,
            part: Part::Coredumps,
            size: Some(CacheSize::Exact(8)),
        })
    );
}

#[test]
fn snapds_cache_is_offered_with_an_unknown_size() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("var/lib/snapd/cache")).unwrap();
    assert_eq!(
        preview(root, Part::SnapdCache, uid(), SystemTime::now()),
        Some(Entry::Sweep {
            files: 0,
            part: Part::SnapdCache,
            size: None,
        })
    );
}

#[test]
fn a_missing_empty_linked_or_foreign_folder_offers_nothing() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    let now = SystemTime::now();
    // Missing.
    for part in SWEEPS {
        assert_eq!(preview(root, part, uid(), now), None, "{part:?}");
    }
    // Empty.
    fs::create_dir_all(root.join("var/crash")).unwrap();
    assert_eq!(preview(root, Part::CrashReports, uid(), now), None);
    // Linked: the folder itself is a link to one that has reports.
    file(root, "real/a.crash", 1, now);
    file(root, "real/core.1", 1, now);
    fs::create_dir_all(root.join("var/lib/systemd")).unwrap();
    std::os::unix::fs::symlink(root.join("real"), root.join("var/lib/systemd/coredump")).unwrap();
    assert!(!owned_dir(&root.join("var/lib/systemd/coredump"), uid()));
    assert_eq!(preview(root, Part::Coredumps, uid(), now), None);
    // Owned by someone else.
    file(root, "var/crash/a.crash", 1, now);
    assert!(preview(root, Part::CrashReports, uid(), now).is_some());
    assert!(!owned_dir(&root.join("var/crash"), uid().wrapping_add(1)));
    assert_eq!(
        preview(root, Part::CrashReports, uid().wrapping_add(1), now),
        None
    );
    // A file where the folder should be.
    fs::create_dir_all(root.join("var/lib/snapd")).unwrap();
    fs::write(root.join("var/lib/snapd/cache"), b"").unwrap();
    assert_eq!(preview(root, Part::SnapdCache, uid(), now), None);
}
