//! Removing a worktree is confirmed only for this computer's own Herdr, and
//! its folder is resolved off the UI thread; a closed workspace's confirm
//! names its host.
use crate::{
    pull_request::Origin,
    remote::confirmed::{Confirmed, Unconfirmable, host_name, worktree},
};

#[test]
fn only_this_computers_herdr_removes_a_worktree() {
    assert_eq!(worktree::local_only(Some(&Origin::Local)), Ok(()));
    assert_eq!(
        worktree::local_only(Some(&Origin::Ssh("dev@box".into()))),
        Err(Unconfirmable::NotLocal)
    );
    assert_eq!(worktree::local_only(None), Err(Unconfirmable::NotLocal));
}

#[test]
fn a_host_is_named_as_data() {
    let named = host_name(Some(&Origin::Ssh("dev@box\u{202E}\u{200B}x".into())));
    assert_eq!(named, "dev@box  x");
    assert_eq!(host_name(Some(&Origin::Local)), "this computer's Herdr");
}

#[cfg(unix)]
fn git(dir: &std::path::Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["-c", "user.name=Test", "-c", "user.email=test@example.com"])
        .args(args)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?} failed");
}

#[cfg(unix)]
#[test]
fn the_daemons_folder_must_still_resolve_to_the_confirmed_worktree() {
    let dir = tempfile::tempdir().unwrap();
    let tree = dir.path().join("tree");
    std::fs::create_dir(&tree).unwrap();
    git(&tree, &["init", "-q", "-b", "main"]);
    std::fs::write(tree.join("a.txt"), "one\n").unwrap();
    git(&tree, &["add", "a.txt"]);
    git(&tree, &["commit", "-q", "-m", "init"]);
    let link = dir.path().join("link");
    std::os::unix::fs::symlink(&tree, &link).unwrap();
    let base = worktree::RemoveWorktreeTarget {
        boot_id: "b1".into(),
        cwd: link.to_string_lossy().into_owned(),
        endpoint: 0,
        generation: 1,
        head: String::new(),
        label: "wt".into(),
        path: link.clone(),
        window: gpui::WindowId::from(1u64),
        workspace_id: "ws-1".into(),
    };
    let Confirmed::RemoveWorktree(target) =
        worktree::complete_remove_worktree(base).unwrap().target
    else {
        panic!("expected RemoveWorktree");
    };
    assert_eq!(target.path, tree.canonicalize().unwrap());
    assert_eq!(worktree::verify_remove_worktree(&target), Ok(()));
    // The same name now leads to another folder.
    std::fs::remove_file(&link).unwrap();
    std::fs::create_dir(&link).unwrap();
    assert_eq!(
        worktree::verify_remove_worktree(&target),
        Err(Unconfirmable::Changed)
    );
}
