//! An offered unit's folder is resolved only under `$HOME`; one elsewhere
//! is kept as the daemon named it, so no scan blocks on a hung mount there.
#![cfg(unix)]

use super::*;
use std::os::unix::fs::symlink;

/// Classifies one long-running unit in `dir` with `$HOME` at `home`, and
/// gives the folder it was offered with.
fn folder(home: &Path, dir: &Path) -> Option<PathBuf> {
    let paths = Paths {
        home: Some(home.to_path_buf()),
        ..Paths::default()
    };
    let container = in_project(container(1, "app"), "app", &dir.to_string_lossy());
    let mut items = DockerItems {
        listed: Some(vec![id(1)]),
        running: units(&[container]),
        ..DockerItems::default()
    };
    let now = time("2026-12-22T00:00:00Z");
    classify_with(
        &mut items,
        &RunningPolicy::default(),
        &paths,
        now,
        None,
        || true,
    );
    let [offered] = &items.offered[..] else {
        panic!("{:?}", items.offered);
    };
    assert_eq!(offered.why, [Why::LongRunning]);
    offered.folder.clone()
}

#[test]
fn only_a_folder_under_home_is_resolved() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    let home = root.join("home");
    let real = root.join("real");
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&real).unwrap();
    symlink(&real, home.join("link")).unwrap();
    symlink(&real, root.join("link")).unwrap();
    assert_eq!(folder(&home, &home.join("link")), Some(real));
    assert_eq!(folder(&home, &root.join("link")), Some(root.join("link")));
}
