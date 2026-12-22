//! (a): a project folder gone from `$HOME`, walked without following links.
#![cfg(unix)]
use super::*;
use std::os::unix::fs::symlink;

fn temp_home() -> (tempfile::TempDir, PathBuf) {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap();
    (temp, home)
}

const SAME: fn(&Path) -> Option<u64> = |_| Some(1);

#[test]
fn only_a_folder_gone_from_home_on_its_device_is_orphaned() {
    let (_temp, home) = temp_home();
    assert_eq!(orphaned_with(&home.join("a/b"), &home, SAME), Some(false));
    // It exists, is home, is outside home, is relative, or has `..`.
    std::fs::create_dir(home.join("here")).unwrap();
    assert_eq!(orphaned_with(&home.join("here"), &home, SAME), None);
    assert_eq!(orphaned_with(&home, &home, SAME), None);
    assert_eq!(
        orphaned_with(Path::new("/nonexistent-ofa/x"), &home, SAME),
        None
    );
    assert_eq!(orphaned_with(Path::new("a/b"), &home, SAME), None);
    assert_eq!(orphaned_with(&home.join("here/../gone"), &home, SAME), None);
    // The nearest folder is on another device, or its device does not read.
    let mut devices = 0;
    let other = |_: &Path| {
        devices += 1;
        Some(devices)
    };
    assert_eq!(orphaned_with(&home.join("a/b"), &home, other), None);
    assert_eq!(orphaned_with(&home.join("a/b"), &home, |_| None), None);
    // A file where a folder should be is not "gone".
    std::fs::write(home.join("file"), "").unwrap();
    assert_eq!(orphaned_with(&home.join("file/x"), &home, SAME), None);
    // Removable media never count, even as home.
    assert_eq!(
        orphaned_with(Path::new("/media/u/x"), Path::new("/media/u"), SAME),
        None
    );
    assert_eq!(
        orphaned_with(Path::new("/mnt/x"), Path::new("/mnt"), SAME),
        None
    );
    // The real device check agrees for a plain folder.
    assert_eq!(orphaned(&home.join("a/b"), &home), Some(false));
}

#[test]
fn a_link_anywhere_below_home_is_never_orphaned() {
    let (_temp, home) = temp_home();
    std::fs::create_dir(home.join("real")).unwrap();
    symlink(home.join("real"), home.join("link")).unwrap();
    symlink("/nonexistent-ofa", home.join("dangling")).unwrap();
    // `link/x` is missing behind a link to a folder that exists.
    assert_eq!(orphaned_with(&home.join("link/x"), &home, SAME), None);
    assert_eq!(orphaned_with(&home.join("dangling/x"), &home, SAME), None);
    assert_eq!(orphaned_with(&home.join("dangling"), &home, SAME), None);
    // The real path still counts.
    assert_eq!(
        orphaned_with(&home.join("real/x"), &home, SAME),
        Some(false)
    );
}

#[test]
fn home_itself_may_be_a_link() {
    let (_temp, root) = temp_home();
    std::fs::create_dir(root.join("data")).unwrap();
    symlink(root.join("data"), root.join("home")).unwrap();
    let home = root.join("home");
    assert_eq!(orphaned_with(&home.join("gone"), &home, SAME), Some(false));
}

#[test]
fn a_folder_gone_inside_a_git_work_tree_is_flagged() {
    let (_temp, home) = temp_home();
    std::fs::create_dir_all(home.join("repo/.git")).unwrap();
    std::fs::create_dir(home.join("repo/sub")).unwrap();
    assert_eq!(
        orphaned_with(&home.join("repo/sub/stack"), &home, SAME),
        Some(true)
    );
    assert_eq!(
        orphaned_with(&home.join("repo/stack"), &home, SAME),
        Some(true)
    );
    // A linked worktree has a `.git` file.
    std::fs::create_dir(home.join("wt")).unwrap();
    std::fs::write(home.join("wt/.git"), "gitdir: /x").unwrap();
    assert_eq!(
        orphaned_with(&home.join("wt/stack"), &home, SAME),
        Some(true)
    );
    // `$HOME/.git` (dotfiles) does not make every folder a work tree.
    std::fs::create_dir(home.join(".git")).unwrap();
    assert_eq!(
        orphaned_with(&home.join("plain/stack"), &home, SAME),
        Some(false)
    );
}

#[test]
fn an_unreadable_folder_is_not_gone() {
    use std::os::unix::fs::PermissionsExt;
    let (_temp, home) = temp_home();
    let locked = home.join("locked");
    std::fs::create_dir(&locked).unwrap();
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    // Root reads anything, so the check would prove nothing.
    let root = std::fs::read_dir(&locked).is_ok();
    let gone = orphaned_with(&locked.join("x"), &home, SAME);
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o700)).unwrap();
    if !root {
        assert_eq!(gone, None);
    }
}
