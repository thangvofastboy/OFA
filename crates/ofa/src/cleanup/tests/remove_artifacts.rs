//! Removing a project artifact found outside a repository: what it is
//! checked for again first.
// Only Unix deletes caches.
#![cfg(unix)]

use super::*;
use crate::cleanup::{
    CacheSize,
    caches::{Cache, Caches, repo_top},
    docker::{Docker, Unavailable},
    remove::{Changed, Outcome, Reason, Selection, remove_with},
    worktrees::Worktrees,
};
use crate::pull_request::PullRequest;
use std::sync::atomic::AtomicBool;

/// A canonical project folder `web` holding `package.json` and an artifact
/// `name` with a file in it, and the cache the walk would have found there
/// outside any repository.
fn project(name: &str, kind: Kind) -> (tempfile::TempDir, PathBuf, Cache) {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let web = temp.path().canonicalize().unwrap().join("web");
    touch(&web, "package.json");
    touch(&web, &format!("{name}/data"));
    let cache = Cache {
        busy: false,
        kind,
        outside_repo: true,
        path: web.join(name),
        root: web.clone(),
        size: CacheSize::Exact(0),
        walked: true,
    };
    (temp, web, cache)
}

fn remove_one(cache: Cache) -> Outcome {
    let report = Report {
        caches: Caches {
            found: vec![cache],
            ..Caches::default()
        },
        docker: Docker::Unavailable(Unavailable::NotInstalled),
        home: Default::default(),
        system: Default::default(),
        worktrees: Worktrees::default(),
    };
    let selection = Selection::new(
        report.items(),
        &crate::sidebar::layout_tests::snapshot(0),
        |_| None::<&PullRequest>,
    );
    let docker = PathBuf::from("/nonexistent/ofa-test/docker");
    remove_with(
        selection,
        remove::tools(&docker),
        &AtomicBool::new(false),
        |_| {},
    )
}

fn changed(outcome: &Outcome) -> Vec<&Changed> {
    assert!(outcome.done.is_empty(), "{:?}", outcome.done);
    outcome
        .skipped
        .iter()
        .map(|skipped| match &skipped.reason {
            Reason::Changed(changed) => changed,
            other => panic!("{other:?}"),
        })
        .collect()
}

#[test]
fn an_artifact_outside_a_repository_is_removed_on_its_marker() {
    let (_temp, web, cache) = project(".parcel-cache", Kind::ParcelCache);
    let outcome = remove_one(cache);
    assert!(outcome.skipped.is_empty(), "{:?}", outcome.skipped);
    assert_eq!(outcome.done.len(), 1);
    assert!(!web.join(".parcel-cache").exists());
    assert!(web.join("package.json").is_file());
}

#[test]
fn one_now_in_a_new_repository_that_keeps_it_is_skipped() {
    let (_temp, web, cache) = project(".parcel-cache", Kind::ParcelCache);
    git_in(&web, &["init", "-q", "-b", "main"]);
    let outcome = remove_one(cache);
    assert!(matches!(changed(&outcome)[..], [Changed::GitKeeps]));
    assert!(web.join(".parcel-cache/data").is_file());
}

#[test]
fn one_whose_marker_is_gone_is_skipped() {
    let (_temp, web, cache) = project(".parcel-cache", Kind::ParcelCache);
    fs::remove_file(web.join("package.json")).unwrap();
    let outcome = remove_one(cache);
    assert!(matches!(changed(&outcome)[..], [Changed::MarkerGone]));
    assert!(web.join(".parcel-cache/data").is_file());
}

#[test]
fn one_swapped_for_a_link_is_not_followed() {
    let (temp, web, cache) = project(".parcel-cache", Kind::ParcelCache);
    let outside = temp.path().join("outside");
    touch(&outside, "keep.txt");
    fs::remove_dir_all(web.join(".parcel-cache")).unwrap();
    std::os::unix::fs::symlink(&outside, web.join(".parcel-cache")).unwrap();
    let outcome = remove_one(cache);
    assert!(matches!(changed(&outcome)[..], [Changed::Link]));
    assert!(outside.join("keep.txt").is_file());
}

#[test]
fn a_pycache_holding_a_source_file_is_skipped() {
    let (_temp, web, cache) = project("__pycache__", Kind::Python);
    fs::rename(web.join("__pycache__/data"), web.join("__pycache__/m.pyc")).unwrap();
    touch(&web, "__pycache__/notes.py");
    let outcome = remove_one(cache);
    assert!(matches!(changed(&outcome)[..], [Changed::MarkerGone]));
    assert!(web.join("__pycache__/notes.py").is_file());
}

#[test]
fn a_kind_that_needs_git_is_never_removed_outside_a_repository() {
    let (_temp, web, cache) = project("dist", Kind::Dist);
    let outcome = remove_one(cache);
    assert!(matches!(changed(&outcome)[..], [Changed::MarkerGone]));
    assert!(web.join("dist/data").is_file());
}

#[test]
fn a_scanned_in_repository_cache_whose_repository_is_gone_is_skipped() {
    let (_temp, web, mut cache) = project(".parcel-cache", Kind::ParcelCache);
    cache.outside_repo = false;
    let outcome = remove_one(cache);
    assert!(matches!(changed(&outcome)[..], [Changed::MarkerGone]));
    assert!(web.join(".parcel-cache/data").is_file());
}

#[test]
fn a_dotfiles_repository_at_home_is_not_taken_as_the_repository() {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let home = temp.path().canonicalize().unwrap().join("home");
    fs::create_dir(&home).unwrap();
    git_in(&home, &["init", "-q", "-b", "main"]);
    fs::write(home.join(".gitignore"), "*\n").unwrap();
    touch(&home, "web/package.json");
    touch(&home, "web/dist/app.js");
    let dist = home.join("web/dist");
    assert_eq!(repo_top(&dist, Some(&home)), None);
    // Without the home folder the dotfiles repository would answer.
    assert_eq!(repo_top(&dist, None), Some(home.clone()));
    // A repository below the home folder still counts.
    git_in(&home.join("web"), &["init", "-q", "-b", "main"]);
    assert_eq!(repo_top(&dist, Some(&home)), Some(home.join("web")));
}
