//! Line caps: lines sorted by size before each group's cap, so a small
//! group such as Logs is not pushed out by larger ones.
use super::*;
use crate::cleanup::overview::{MAX_ENTRY_LINES, MAX_LINES};
use crate::cleanup::{HomeEntry, HomeScope};
use fixtures::{Cache, FileId, Package, Snap};

fn report() -> Report {
    Report {
        caches: Default::default(),
        docker: Docker::Unavailable(Unavailable::NotInstalled),
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    }
}

fn cache(n: u64) -> Cache {
    let root = PathBuf::from(format!("/w/{n}"));
    Cache {
        busy: false,
        kind: Kind::GradleBuild,
        outside_repo: false,
        path: root.join("build"),
        root,
        size: CacheSize::Exact(n),
        walked: false,
    }
}

fn entry(kind: ItemKind, name: &str, bytes: u64) -> HomeEntry {
    let id = FileId { dev: 1, ino: 2 };
    HomeEntry {
        id,
        kind,
        name: name.into(),
        path: PathBuf::from("/home/u/.cache").join(name),
        root: PathBuf::from("/home/u/.cache"),
        root_id: id,
        scope: HomeScope::Whole,
        size: CacheSize::Exact(bytes),
        ticked: true,
    }
}

#[test]
fn caches_keep_the_largest_lines_when_capped() {
    let mut found = report();
    // Smallest first, so the scan's order alone would keep the smallest.
    found.caches.found = (1..=(MAX_LINES as u64 + 5)).map(cache).collect();
    let group = Overview::new(&found, &[]).caches;
    assert_eq!(group.count, MAX_LINES + 5);
    assert!(group.truncated);
    let sizes: Vec<u64> = group.lines.iter().map(|line| line.size.bytes).collect();
    let want: Vec<u64> = (6..=(MAX_LINES as u64 + 5)).rev().collect();
    assert_eq!(sizes, want);
}

#[test]
fn a_large_log_is_not_hidden_by_many_smaller_app_caches() {
    let mut found = report();
    found.home.found = (0..30)
        .map(|n| entry(ItemKind::AppCache, &format!("app{n}"), 1 << 20))
        .chain([entry(ItemKind::UserLog, "big.log", 1 << 30)])
        .collect();
    let group = Overview::new(&found, &[]).home;
    assert_eq!(group.count, 31);
    assert_eq!(group.lines.len(), MAX_ENTRY_LINES);
    assert_eq!(group.lines[0].kind, ItemKind::UserLog);
    assert_eq!(group.lines[0].name, "big.log");
}

#[test]
fn equal_sizes_keep_the_scan_order() {
    let mut found = report();
    found.home.found = ["b", "a", "c"]
        .into_iter()
        .map(|name| entry(ItemKind::AppCache, name, 7))
        .collect();
    let names: Vec<String> = Overview::new(&found, &[])
        .home
        .lines
        .into_iter()
        .map(|line| line.name)
        .collect();
    assert_eq!(names, ["b", "a", "c"]);
}

#[test]
fn one_entry_system_parts_come_before_the_package_and_snap_lists() {
    let mut found = report();
    let snap = |name: &str, size| {
        SystemEntry::Snap(Snap {
            name: name.into(),
            revision: "1".into(),
            size,
        })
    };
    found.system.found = vec![
        SystemEntry::Package(Package {
            kernel: false,
            name: "libfoo".into(),
        }),
        snap("small", Some(10)),
        snap("huge", Some(1 << 40)),
        SystemEntry::AptCache(CacheSize::Exact(5)),
        snap("unknown", None),
        SystemEntry::Journal(100),
    ];
    let kinds: Vec<(ItemKind, String)> = Overview::new(&found, &[])
        .system
        .lines
        .into_iter()
        .map(|line| (line.kind, line.name))
        .collect();
    let want = [
        (ItemKind::Journal, ""),
        (ItemKind::AptCache, ""),
        (ItemKind::SnapRevision, "huge 1"),
        (ItemKind::SnapRevision, "small 1"),
        (ItemKind::AptPackage, "libfoo"),
        (ItemKind::SnapRevision, "unknown 1"),
    ]
    .map(|(kind, name)| (kind, name.to_owned()));
    assert_eq!(kinds, want);
}
