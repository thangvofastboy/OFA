#![allow(clippy::unwrap_used)]
use super::super::{Batch, batch::single_program_args, commands, prompts_for};
use super::*;
use crate::cleanup::system::{FIND, sweep::sweep_find_args};
use std::{
    fs::{self, File},
    path::PathBuf,
    process::Command,
    time::Duration,
};

mod after_error;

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

fn sweep_item(part: Part) -> Item {
    Item(Target::System(Entry::Sweep {
        files: 1,
        part,
        size: Some(CacheSize::Exact(1)),
    }))
}

/// Runs the helper's `find` expression for `part` on `dir`, deleting.
fn sweep(part: Part, dir: &Path) {
    let args = sweep_find_args(part, dir.to_str().unwrap()).unwrap();
    // Never anything but the fixture.
    assert!(Path::new(&args[0]).starts_with(dir), "{args:?}");
    let status = Command::new(FIND).args(&args).status().unwrap();
    assert!(status.success(), "{args:?}");
}

/// Of `files`, each of a distinct power of two bytes, the total of those
/// gone: it says exactly which went.
fn gone(root: &Path, files: &[(&str, usize)]) -> u64 {
    files
        .iter()
        .filter(|(path, _)| fs::symlink_metadata(root.join(path)).is_err())
        .map(|(_, bytes)| *bytes as u64)
        .sum()
}

#[test]
fn find_deletes_exactly_the_rotated_logs_the_preview_offered() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    let old = hours_ago(3);
    let files = [
        // Offered.
        ("var/log/syslog.1", 1),
        ("var/log/dpkg.log.2.gz", 2),
        ("var/log/x.old", 4),
        ("var/log/messages-20261221", 8),
        ("var/log/a/b/deep.1", 16),
        // Kept: the journal's, current, numbered data, too deep, too new.
        ("var/log/journal/m/system@x.journal", 32),
        ("var/log/journal/x.1", 64),
        ("var/log/syslog", 128),
        ("var/log/mysql/mysql-bin.000123", 256),
        ("var/log/a/b/c/deeper.1", 512),
        ("var/log/fresh.1", 1024),
    ];
    for (path, bytes) in files {
        let mtime = if path.ends_with("fresh.1") {
            SystemTime::now()
        } else {
            old
        };
        file(root, path, bytes, mtime);
    }
    let target = file(root, "elsewhere/hostname-copy", 2048, old);
    std::os::unix::fs::symlink(&target, root.join("var/log/evil.1")).unwrap();

    let offered = preview(root, Part::RotatedLogs, uid(), SystemTime::now());
    sweep(Part::RotatedLogs, &root.join("var/log"));

    assert_eq!(
        offered,
        Some(Entry::Sweep {
            files: 5,
            part: Part::RotatedLogs,
            size: Some(CacheSize::Exact(31)),
        })
    );
    assert_eq!(gone(root, &files), 31);
    // The journal is whole, and the link stays with its target untouched.
    assert!(root.join("var/log/journal/m").is_dir());
    assert!(
        fs::symlink_metadata(root.join("var/log/evil.1"))
            .unwrap()
            .is_symlink()
    );
    assert_eq!(fs::read(&target).unwrap().len(), 2048);
    assert_eq!(
        preview(root, Part::RotatedLogs, uid(), SystemTime::now()),
        None
    );
}

#[test]
fn find_deletes_exactly_the_crash_reports_core_dumps_and_snapd_files_offered() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    let now = SystemTime::now();
    let files = [
        ("var/crash/a.crash", 1),
        ("var/crash/b.upload", 2),
        ("var/crash/c.uploaded", 4),
        ("var/lib/systemd/coredump/core.x.1.zst", 8),
        ("var/lib/snapd/cache/abc", 16),
        // Kept.
        ("var/crash/d.txt", 32),
        ("var/crash/sub/e.crash", 64),
        ("var/lib/systemd/coredump/core", 128),
        ("var/lib/systemd/coredump/notcore.1", 256),
        ("var/lib/snapd/cache/sub/f", 512),
    ];
    for (path, bytes) in files {
        file(root, path, bytes, now);
    }
    let target = file(root, "elsewhere/g", 1024, now);
    std::os::unix::fs::symlink(&target, root.join("var/crash/g.crash")).unwrap();

    let offered = [Part::CrashReports, Part::Coredumps].map(|part| preview(root, part, uid(), now));
    for (part, dir) in [
        (Part::CrashReports, "var/crash"),
        (Part::Coredumps, "var/lib/systemd/coredump"),
        (Part::SnapdCache, "var/lib/snapd/cache"),
    ] {
        sweep(part, &root.join(dir));
    }

    assert_eq!(
        offered,
        [
            Some(Entry::Sweep {
                files: 3,
                part: Part::CrashReports,
                size: Some(CacheSize::Exact(7)),
            }),
            Some(Entry::Sweep {
                files: 1,
                part: Part::Coredumps,
                size: Some(CacheSize::Exact(8)),
            }),
        ]
    );
    assert_eq!(gone(root, &files), 31);
    assert!(root.join("var/crash/g.crash").is_symlink());
    assert_eq!(fs::read(&target).unwrap().len(), 1024);
}

#[test]
fn a_linked_foreign_or_emptied_folder_is_gone_before_the_batch() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    let now = SystemTime::now();
    file(root, "real/core.1", 1, now);
    fs::create_dir_all(root.join("var/lib/systemd")).unwrap();
    std::os::unix::fs::symlink(root.join("real"), root.join("var/lib/systemd/coredump")).unwrap();
    fs::create_dir_all(root.join("var/log")).unwrap();
    file(root, "var/crash/a.crash", 1, now);

    let mut sweeps = Vec::new();
    let mut outcome = Outcome::default();
    let items = [Part::Coredumps, Part::RotatedLogs, Part::CrashReports].map(sweep_item);
    // Owned by someone else.
    prepare_sweeps(
        root,
        uid().wrapping_add(1),
        vec![items[2].clone()],
        &mut sweeps,
        &mut outcome,
    );
    // A link, and a folder with nothing to delete.
    prepare_sweeps(root, uid(), items[..2].to_vec(), &mut sweeps, &mut outcome);

    assert!(sweeps.is_empty());
    assert_eq!(outcome.skipped.len(), 3);
    assert!(
        outcome
            .skipped
            .iter()
            .all(|skipped| matches!(skipped.reason, Reason::Changed(Changed::Gone)))
    );
}

#[test]
fn a_second_item_for_a_sweep_or_one_that_is_not_a_sweep_is_refused() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    file(root, "var/crash/a.crash", 1, SystemTime::now());
    let mut sweeps = Vec::new();
    let mut outcome = Outcome::default();
    let items = vec![
        sweep_item(Part::CrashReports),
        sweep_item(Part::CrashReports),
    ];
    prepare_sweeps(root, uid(), items, &mut sweeps, &mut outcome);
    assert_eq!(sweeps.len(), 1);
    assert!(matches!(
        outcome.skipped.as_slice(),
        [Skipped {
            reason: Reason::Unsupported,
            ..
        }]
    ));
    // A sweep naming a part that is not one never reaches the batch.
    let (grouped, other) = commands([sweep_item(Part::AptCache), sweep_item(Part::Coredumps)]);
    assert_eq!(other, [sweep_item(Part::AptCache)]);
    assert_eq!(
        grouped,
        [(Part::Coredumps, vec![sweep_item(Part::Coredumps)])]
    );
}

#[test]
fn what_a_sweep_freed_is_measured_again_afterwards() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    let now = SystemTime::now();
    let a = file(root, "var/crash/a.crash", 1, now);
    let b = file(root, "var/crash/b.crash", 2, now);
    file(root, "var/crash/c.crash", 4, now);
    fs::create_dir_all(root.join("var/lib/snapd/cache")).unwrap();
    let mut sweeps = Vec::new();
    let mut outcome = Outcome::default();
    prepare_sweeps(
        root,
        uid(),
        vec![sweep_item(Part::CrashReports), sweep_item(Part::SnapdCache)],
        &mut sweeps,
        &mut outcome,
    );
    assert!(outcome.skipped.is_empty());

    fs::remove_file(a).unwrap();
    fs::remove_file(b).unwrap();
    let exact = |bytes| Freed {
        at_least: false,
        bytes,
        up_to: false,
    };
    assert_eq!(sweep_freed(root, &sweeps[0]), exact(3));
    fs::remove_dir_all(root.join("var/crash")).unwrap();
    // Nothing offered any more: all of it went.
    assert_eq!(sweep_freed(root, &sweeps[0]), exact(7));
    // Only root reads snapd's cache: at least nothing.
    assert_eq!(
        sweep_freed(root, &sweeps[1]),
        Freed {
            at_least: true,
            bytes: 0,
            up_to: false,
        }
    );
}

#[test]
fn a_sweep_never_runs_outside_the_helper() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    file(root, "var/crash/a.crash", 1, SystemTime::now());
    let mut batch = Batch::default();
    let mut outcome = Outcome::default();
    prepare_sweeps(
        root,
        uid(),
        vec![sweep_item(Part::CrashReports)],
        &mut batch.sweeps,
        &mut outcome,
    );
    assert_eq!(batch.op_count(), 1);
    assert_eq!(single_program_args(&batch), None);
}

#[test]
fn a_sweep_always_asks_for_the_password_once() {
    let apt = Item(Target::System(Entry::AptCache(CacheSize::Exact(1))));
    for polkit_installed in [false, true] {
        assert_eq!(
            prompts_for(&[sweep_item(Part::RotatedLogs)], polkit_installed),
            1
        );
        assert_eq!(
            prompts_for(
                &[apt.clone(), sweep_item(Part::CrashReports)],
                polkit_installed
            ),
            1
        );
    }
}
