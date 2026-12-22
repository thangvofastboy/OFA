use super::*;
use crate::cleanup::caches::{
    CacheSize, check_ignore_input, find, find_within, kind_of, parse_ignored, scan_root, size,
    untracked,
};
use std::time::{Duration, Instant};

fn later() -> Instant {
    Instant::now() + Duration::from_secs(30)
}

fn never() -> bool {
    false
}

#[test]
fn a_directory_is_a_cache_only_beside_its_kinds_marker() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    for dir in [
        "target",
        "node_modules",
        "build",
        ".gradle",
        "__pycache__",
        "dist",
    ] {
        fs::create_dir_all(root.join(dir)).unwrap();
    }
    for name in ["target", "node_modules", "build", ".gradle", "dist"] {
        assert_eq!(kind_of(root, name), None, "{name} without its marker");
    }
    assert_eq!(kind_of(root, "__pycache__"), Some(Kind::Python));
    assert_eq!(kind_of(root, "src"), None);

    // Cargo needs its manifest and Cargo's own tag in the directory.
    touch(root, "Cargo.toml");
    assert_eq!(kind_of(root, "target"), None);
    touch(root, "target/.rustc_info.json");
    assert_eq!(kind_of(root, "target"), Some(Kind::Cargo));
    fs::remove_file(root.join("target/.rustc_info.json")).unwrap();
    touch(root, "target/CACHEDIR.TAG");
    assert_eq!(kind_of(root, "target"), Some(Kind::Cargo));

    touch(root, "package.json");
    assert_eq!(kind_of(root, "node_modules"), Some(Kind::Node));
    touch(root, "build.gradle.kts");
    assert_eq!(kind_of(root, "build"), Some(Kind::GradleBuild));
    touch(root, "settings.gradle");
    assert_eq!(kind_of(root, ".gradle"), Some(Kind::Gradle));
    // `dist` beside `package.json` is a kind; only Git decides it is offered.
    assert_eq!(kind_of(root, "dist"), Some(Kind::Dist));
}

#[test]
fn a_marker_that_is_a_directory_does_not_count() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path();
    fs::create_dir_all(root.join("package.json")).unwrap();
    fs::create_dir_all(root.join("node_modules")).unwrap();
    assert_eq!(kind_of(root, "node_modules"), None);
}

#[test]
fn the_walk_finds_nested_projects_but_not_inside_git_node_modules_or_nested_repositories() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    touch(&root, "web/package.json");
    touch(&root, "web/node_modules/left-pad/index.js");
    // A package's own node_modules is inside one already found.
    touch(&root, "web/node_modules/left-pad/package.json");
    touch(&root, "web/node_modules/left-pad/node_modules/x/index.js");
    touch(&root, "app/src/__pycache__/m.pyc");
    touch(&root, ".git/package.json");
    touch(&root, ".git/node_modules/x");
    // A nested repository, linked worktree or submodule, is its own root.
    touch(&root, "nested/.git");
    touch(&root, "nested/package.json");
    touch(&root, "nested/node_modules/x");
    let found = find(&root, later(), &never).unwrap();
    assert!(!found.incomplete);
    let found = found.found;
    assert_eq!(
        found,
        [
            (root.join("app/src/__pycache__"), Kind::Python),
            (root.join("web/node_modules"), Kind::Node),
        ]
    );
}

#[cfg(unix)]
#[test]
fn the_walk_never_follows_a_link_or_leaves_its_root() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let base = temp.path().canonicalize().unwrap();
    let root = base.join("root");
    let outside = base.join("outside");
    touch(&outside, "Cargo.toml");
    touch(&outside, "target/CACHEDIR.TAG");
    touch(&outside, "deep/package.json");
    touch(&outside, "deep/node_modules/x");
    touch(&root, "Cargo.toml");
    std::os::unix::fs::symlink(outside.join("target"), root.join("target")).unwrap();
    std::os::unix::fs::symlink(outside.join("deep"), root.join("deep")).unwrap();
    assert_eq!(find(&root, later(), &never).unwrap().found, []);
    // Every path found is under the root, never the root itself.
    touch(&root, "__pycache__/m.pyc");
    for (path, _) in find(&root, later(), &never).unwrap().found {
        assert!(path.starts_with(&root) && path != root);
    }
}

#[test]
fn an_unreadable_root_is_an_error_and_cancelling_stops_the_walk() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let missing = temp.path().join("missing");
    assert!(matches!(
        find(&missing, later(), &never),
        Err(Error::Read { path, .. }) if path == missing
    ));
    assert!(matches!(
        find(temp.path(), later(), &|| true),
        Err(Error::Cancelled)
    ));
}

#[test]
fn only_a_clear_answer_from_git_lets_a_directory_through() {
    assert_eq!(
        check_ignore_input(&["target", "web/node_modules"]),
        "target\0web/node_modules\0"
    );
    assert_eq!(
        parse_ignored(Some(0), b"target\0web/node_modules\0").unwrap(),
        ["target", "web/node_modules"]
    );
    assert!(parse_ignored(Some(1), b"").unwrap().is_empty());
    for code in [Some(128), None] {
        assert!(parse_ignored(code, b"target\0").is_err(), "{code:?}");
    }
    let dirs = ["target", "web/node_modules", "web/node"];
    assert_eq!(untracked(&dirs, b"", false), dirs);
    // A tracked file under one directory rules out that one only; a
    // sibling sharing its name's start is not inside it.
    assert_eq!(
        untracked(&dirs, b"web/node_modules/patched.js\0", false),
        ["target", "web/node"]
    );
    assert_eq!(
        untracked(&dirs, b"target\0", false),
        ["web/node_modules", "web/node"]
    );
    // Output cut short clears nothing.
    assert!(untracked(&dirs, b"", true).is_empty());
}

#[test]
fn a_walk_stopped_by_its_budget_or_deadline_says_so() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    touch(&root, "a/__pycache__/m.pyc");
    touch(&root, "b/c/d/e.txt");
    assert!(!find_within(&root, later(), 100, &never).unwrap().incomplete);
    assert!(find_within(&root, later(), 1, &never).unwrap().incomplete);
    assert!(find(&root, Instant::now(), &never).unwrap().incomplete);
}

#[test]
fn past_its_deadline_a_checkout_checks_nothing_more_and_is_incomplete() {
    let (_temp, root) = repo();
    fs::write(root.join(".gitignore"), "__pycache__/\n").unwrap();
    touch(&root, "__pycache__/m.pyc");
    let scanned = scan_root(&root, None, Instant::now(), &never).unwrap();
    assert!(scanned.incomplete);
    assert!(scanned.caches.is_empty());
    let scanned = scan_root(&root, None, later(), &never).unwrap();
    assert!(!scanned.incomplete);
    assert_eq!(scanned.caches.len(), 1);
}

#[test]
fn a_cache_must_be_ignored_and_hold_no_tracked_file() {
    let (_temp, root) = repo();
    fs::write(root.join(".gitignore"), "target/\nnode_modules/\n").unwrap();
    touch(&root, "Cargo.toml");
    touch(&root, "target/CACHEDIR.TAG");
    touch(&root, "target/debug/ofa");
    // Ignored, but a file in it is tracked anyway.
    touch(&root, "package.json");
    touch(&root, "node_modules/patched/index.js");
    git_in(&root, &["add", "-f", "node_modules/patched/index.js"]);
    // A Gradle build directory Git does not ignore.
    touch(&root, "build.gradle");
    touch(&root, "build/out.class");
    let scanned = scan_root(&root, None, later(), &never).unwrap();
    assert!(!scanned.incomplete);
    let caches = scanned.caches;
    assert_eq!(caches.len(), 1, "{caches:?}");
    assert_eq!(caches[0].kind, Kind::Cargo);
    assert_eq!(caches[0].path, root.join("target"));
    assert_eq!(caches[0].root, root);
    assert!(matches!(caches[0].size, CacheSize::Exact(bytes) if bytes > 0));
}

#[test]
fn outside_a_repository_nothing_is_offered() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path().canonicalize().unwrap();
    touch(&root, "__pycache__/m.pyc");
    // check-ignore fails outside a repository: an error, never a yes.
    assert!(matches!(
        scan_root(&root, None, later(), &never),
        Err(Error::Failed { operation: "check ignored files", details, .. })
            if details.contains("not a git repository")
    ));
}

#[test]
fn size_adds_up_without_following_links_and_is_a_lower_bound_past_the_deadline() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let dir = temp.path().join("cache");
    touch(&dir, "a/b/c");
    let exact = size(&dir, later(), &never);
    assert!(matches!(exact, CacheSize::Exact(_)));
    #[cfg(unix)]
    {
        let big = temp.path().join("big");
        fs::write(&big, vec![1u8; 1 << 20]).unwrap();
        std::os::unix::fs::symlink(&big, dir.join("link")).unwrap();
        assert!(size(&dir, later(), &never).bytes() < 1 << 20);
    }
    assert!(matches!(
        size(&dir, Instant::now(), &never),
        CacheSize::AtLeast(_)
    ));
    assert_eq!(
        size(&temp.path().join("missing"), later(), &never),
        CacheSize::AtLeast(0)
    );
}
