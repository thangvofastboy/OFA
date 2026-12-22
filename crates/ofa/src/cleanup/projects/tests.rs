#![allow(clippy::unwrap_used)]
//! The walk of the home folder: what it enters, what it offers, and its
//! limits. Every home here is a private temp folder.

use super::{
    walk::{self, Limits, Walked},
    *,
};
use crate::cleanup::home::procs::Process;

mod network;
mod skip_roots;
use std::{
    os::unix::fs::symlink,
    process::Command,
    time::{Duration, Instant},
};

fn touch(root: &Path, path: &str) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, b"x").unwrap();
}

fn dir(root: &Path, path: &str) {
    fs::create_dir_all(root.join(path)).unwrap();
}

fn git_in(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .unwrap();
    assert!(output.status.success(), "git {args:?}: {output:?}");
}

/// A repository at `path` under `home` with one commit.
fn repo(home: &Path, path: &str) -> PathBuf {
    let top = home.join(path);
    dir(home, path);
    git_in(&top, &["init", "-q", "-b", "main"]);
    git_in(&top, &["commit", "-q", "--allow-empty", "-m", "start"]);
    top
}

/// A canonical home folder in a private temp folder.
fn home() -> (tempfile::TempDir, PathBuf) {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap().join("home");
    fs::create_dir(&home).unwrap();
    (temp, home)
}

fn limits() -> Limits {
    Limits {
        deadline: Instant::now() + Duration::from_secs(60),
        depth: 12,
        directories: 10_000,
        found: 100,
    }
}

fn walk_in(home: &Path, skip: &[PathBuf], limits: Limits) -> Walked {
    walk::walk(home, skip, limits, &|| false, &mut |_, _| {}).unwrap()
}

fn found(walked: &Walked, home: &Path) -> Vec<String> {
    let mut paths: Vec<String> = walked
        .found
        .iter()
        .map(|(path, _)| {
            path.strip_prefix(home)
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    paths.sort();
    paths
}

/// [`walk_home`] with no Herdr cache and `processes`.
fn offered(home: &Path, processes: &[Process]) -> Caches {
    let mut caches = Caches::default();
    walk_home(
        home,
        &[],
        limits(),
        processes,
        &mut caches,
        &|| false,
        &mut |_, _| {},
    )
    .unwrap();
    caches
}

fn offered_paths(caches: &Caches, home: &Path) -> Vec<String> {
    let mut paths: Vec<String> = caches
        .found
        .iter()
        .map(|cache| {
            cache
                .path
                .strip_prefix(home)
                .unwrap()
                .to_str()
                .unwrap()
                .to_owned()
        })
        .collect();
    paths.sort();
    paths
}

#[test]
fn hidden_folders_and_environments_are_not_entered_but_a_venv_is_found() {
    let (_temp, home) = home();
    touch(&home, "proj/.venv/pyvenv.cfg");
    touch(&home, "proj/.venv/lib/python3/site/__pycache__/a.pyc");
    touch(&home, "proj/__pycache__/a.pyc");
    touch(&home, ".config/app/__pycache__/a.pyc");
    touch(&home, "proj/node_modules/x/__pycache__/a.pyc");
    touch(&home, "env/pyvenv.cfg");
    touch(&home, "env/lib/__pycache__/a.pyc");
    touch(&home, "miniconda3/conda-meta/history");
    touch(&home, "miniconda3/pkgs/__pycache__/a.pyc");
    let walked = walk_in(&home, &[], limits());
    assert_eq!(found(&walked, &home), ["proj/.venv", "proj/__pycache__"]);
    assert!(!walked.incomplete);
    let kinds: Vec<Kind> = walked.found.iter().map(|(_, kind)| *kind).collect();
    assert!(kinds.contains(&Kind::Venv) && kinds.contains(&Kind::Python));
}

#[test]
fn a_link_is_never_followed_or_offered() {
    let (temp, home) = home();
    let elsewhere = temp.path().canonicalize().unwrap().join("elsewhere");
    touch(&elsewhere, "proj/__pycache__/a.pyc");
    touch(&elsewhere, "venv/pyvenv.cfg");
    symlink(&elsewhere, home.join("linked")).unwrap();
    touch(&home, "proj/x.py");
    symlink(elsewhere.join("venv"), home.join("proj/.venv")).unwrap();
    let walked = walk_in(&home, &[], limits());
    assert!(walked.found.is_empty(), "{:?}", walked.found);
}

#[test]
fn skipped_folders_are_neither_entered_nor_offered() {
    let (_temp, home) = home();
    touch(&home, "herdr/proj/__pycache__/a.pyc");
    touch(&home, "kept/__pycache__/a.pyc");
    touch(&home, "free/__pycache__/a.pyc");
    let skip = [home.join("herdr"), home.join("kept/__pycache__")];
    let walked = walk_in(&home, &skip, limits());
    assert_eq!(found(&walked, &home), ["free/__pycache__"]);
    // The home folder itself skipped walks nothing.
    assert!(
        walk_in(&home, std::slice::from_ref(&home), limits())
            .found
            .is_empty()
    );
}

#[test]
fn the_skip_table_holds_the_tool_folders_but_never_home() {
    let (temp, home) = home();
    let gopath = temp.path().canonicalize().unwrap().join("gopath");
    for path in [".cache", ".cargo", ".config", "snap", "go", "Android"] {
        dir(&home, path);
    }
    fs::create_dir(&gopath).unwrap();
    let env = |name: &str| match name {
        "HOME" => Some(home.clone().into_os_string()),
        // A group root set to the home folder is not a reason to skip it.
        "XDG_DATA_HOME" => Some(home.clone().into_os_string()),
        _ => None,
    };
    let dirs = Dirs::from_env(env).unwrap();
    let skip = skip_top(&dirs, &home, Some(gopath.as_os_str()));
    for path in [".cache", ".cargo", ".config", "snap", "go", "Android"] {
        assert!(skip.contains(&home.join(path)), "{path}: {skip:?}");
    }
    assert!(skip.contains(&gopath));
    assert!(!skip.contains(&home));
    // A folder that does not exist is left out.
    assert!(!skip.contains(&home.join(".rustup")));
}

#[test]
fn the_depth_directory_and_found_budgets_make_the_walk_incomplete() {
    let (_temp, home) = home();
    touch(&home, "a/b/c/__pycache__/a.pyc");
    let shallow = Limits {
        depth: 2,
        ..limits()
    };
    let walked = walk_in(&home, &[], shallow);
    assert!(walked.found.is_empty());
    assert!(walked.incomplete);
    let deep = Limits {
        depth: 3,
        ..limits()
    };
    let walked = walk_in(&home, &[], deep);
    assert_eq!(found(&walked, &home), ["a/b/c/__pycache__"]);
    assert!(!walked.incomplete);

    let few = Limits {
        directories: 2,
        ..limits()
    };
    assert!(walk_in(&home, &[], few).incomplete);

    touch(&home, "x/__pycache__/a.pyc");
    touch(&home, "y/__pycache__/a.pyc");
    let one = Limits {
        found: 1,
        ..limits()
    };
    let walked = walk_in(&home, &[], one);
    assert_eq!(walked.found.len(), 1);
    assert!(walked.incomplete);

    let mut caches = Caches::default();
    walk_home(&home, &[], one, &[], &mut caches, &|| false, &mut |_, _| {}).unwrap();
    assert_eq!(caches.incomplete, std::slice::from_ref(&home));

    let past = Limits {
        deadline: Instant::now(),
        ..limits()
    };
    assert!(walk_in(&home, &[], past).incomplete);
}

#[test]
fn cancelling_stops_the_walk() {
    let (_temp, home) = home();
    touch(&home, "proj/__pycache__/a.pyc");
    let result = walk::walk(&home, &[], limits(), &|| true, &mut |_, _| {});
    assert!(matches!(result, Err(ScanError::Cancelled)));
    let mut caches = Caches::default();
    let result = walk_home(
        &home,
        &[],
        limits(),
        &[],
        &mut caches,
        &|| true,
        &mut |_, _| {},
    );
    assert!(matches!(result, Err(ScanError::Cancelled)));
}

#[test]
fn progress_counts_the_home_folders_own_folders() {
    let (_temp, home) = home();
    dir(&home, "a");
    dir(&home, "b");
    touch(&home, "file");
    let mut steps = Vec::new();
    walk::walk(&home, &[], limits(), &|| false, &mut |done, total| {
        steps.push((done, total));
    })
    .unwrap();
    assert_eq!(steps, [(0, 2), (1, 2)]);
}

#[test]
fn outside_a_repository_only_a_kind_trusted_on_its_marker_is_offered() {
    let (_temp, home) = home();
    touch(&home, "web/package.json");
    dir(&home, "web/dist");
    dir(&home, "web/.parcel-cache");
    touch(&home, "app/build.gradle");
    dir(&home, "app/build");
    let caches = offered(&home, &[]);
    assert_eq!(offered_paths(&caches, &home), ["web/.parcel-cache"]);
    let cache = &caches.found[0];
    assert!(cache.outside_repo && cache.walked && !cache.busy);
    assert_eq!(cache.root, home.join("web"));
    assert_eq!(cache.kind, Kind::ParcelCache);
    assert!(!cache.safe() && !cache.phone_ok());
}

#[test]
fn in_a_repository_git_must_ignore_it_and_track_nothing_in_it() {
    let (_temp, home) = home();
    let top = repo(&home, "code/repo");
    fs::write(top.join(".gitignore"), "dist/\nnode_modules/\n").unwrap();
    touch(&top, "package.json");
    touch(&top, "dist/app.js");
    touch(&top, "node_modules/x/index.js");
    git_in(&top, &["add", "-f", "node_modules/x/index.js"]);
    touch(&top, "android/build.gradle");
    dir(&top, "android/build");
    let caches = offered(&home, &[]);
    assert_eq!(offered_paths(&caches, &home), ["code/repo/dist"]);
    let cache = &caches.found[0];
    assert!(!cache.outside_repo && cache.walked);
    assert_eq!(cache.root, top);
    assert_eq!(cache.kind, Kind::Dist);
    assert!(cache.size.bytes() > 0);
}

#[test]
fn a_nested_repository_answers_for_its_own_artifacts() {
    let (_temp, home) = home();
    let outer = repo(&home, "outer");
    let inner = repo(&home, "outer/inner");
    fs::write(inner.join(".gitignore"), "dist/\n").unwrap();
    touch(&outer, "package.json");
    dir(&outer, "dist");
    touch(&inner, "package.json");
    dir(&inner, "dist");
    let caches = offered(&home, &[]);
    assert_eq!(offered_paths(&caches, &home), ["outer/inner/dist"]);
    assert_eq!(caches.found[0].root, inner);
}

#[test]
fn a_dotfiles_repository_at_home_ignoring_everything_is_no_repository() {
    let (_temp, home) = home();
    git_in(&home, &["init", "-q", "-b", "main"]);
    fs::write(home.join(".gitignore"), "*\n").unwrap();
    touch(&home, "proj/package.json");
    dir(&home, "proj/dist");
    dir(&home, "proj/.parcel-cache");
    assert_eq!(caches::repo_top(&home.join("proj/dist"), Some(&home)), None);
    let caches = offered(&home, &[]);
    // `dist` needs a repository that ignores it; the home one does not count.
    assert_eq!(offered_paths(&caches, &home), ["proj/.parcel-cache"]);
    assert!(caches.found[0].outside_repo);
}

#[test]
fn an_empty_git_folder_does_not_borrow_its_parent_repositorys_answer() {
    let (_temp, home) = home();
    let outer = repo(&home, "outer");
    fs::write(outer.join(".gitignore"), "*\n").unwrap();
    touch(&outer, "proj/package.json");
    dir(&outer, "proj/.git");
    dir(&outer, "proj/dist");
    // Git would answer from `outer`, which ignores everything.
    let caches = offered(&home, &[]);
    assert!(caches.found.is_empty(), "{:?}", caches.found);
}

#[test]
fn a_project_a_program_works_in_is_busy() {
    let (_temp, home) = home();
    touch(&home, "a/package.json");
    dir(&home, "a/.parcel-cache");
    touch(&home, "b/package.json");
    dir(&home, "b/.parcel-cache");
    let working = Process {
        cwd: Some(home.join("a/src")),
        ..Process::default()
    };
    let caches = offered(&home, &[working]);
    let busy: Vec<bool> = {
        let mut found: Vec<&Cache> = caches.found.iter().collect();
        found.sort_by(|left, right| left.path.cmp(&right.path));
        found.iter().map(|cache| cache.busy).collect()
    };
    assert_eq!(busy, [true, false]);
}

#[test]
fn a_cache_a_herdr_checkout_already_offers_is_not_offered_twice() {
    let (_temp, home) = home();
    touch(&home, "a/package.json");
    dir(&home, "a/.parcel-cache");
    let mut caches = Caches::default();
    caches.found.push(Cache {
        busy: false,
        kind: Kind::ParcelCache,
        outside_repo: false,
        path: home.join("a/.parcel-cache"),
        root: home.join("a"),
        size: crate::cleanup::CacheSize::Exact(0),
        walked: false,
    });
    walk_home(
        &home,
        &[],
        limits(),
        &[],
        &mut caches,
        &|| false,
        &mut |_, _| {},
    )
    .unwrap();
    assert_eq!(caches.found.len(), 1);
    assert!(!caches.found[0].walked);
}

#[test]
fn only_network_file_systems_are_not_walked() {
    let home = Path::new("/home/me x/work");
    let none = || None;
    assert!(walk::network(0x6969, home, none));
    assert!(walk::network(0xFE53_4D42, home, none));
    assert!(walk::network(0xFF53_4D42, home, none));
    assert!(!walk::network(0xEF53, home, || panic!(
        "ext4 reads no table"
    )));
    // FUSE: only a block device mount is local; an unknown one is not.
    let table = b"36 35 98:0 / / rw,noatime master:1 - ext4 /dev/root rw\n\
37 36 0:30 / /home/me\\040x rw - fuseblk /dev/sdb1 rw\n"
        .to_vec();
    assert!(!walk::network(0x6573_5546, home, || Some(table.clone())));
    let sshfs = b"37 36 0:30 / /home rw - fuse.sshfs me@host: rw\n".to_vec();
    assert!(walk::network(0x6573_5546, home, || Some(sshfs)));
    assert!(walk::network(0x6573_5546, home, none));
    assert_eq!(walk::mount_type(&table, home), Some(b"fuseblk".to_vec()));
    assert_eq!(
        walk::mount_type(&table, Path::new("/srv")),
        Some(b"ext4".to_vec())
    );
}
