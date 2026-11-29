//! What a removal does when the tree changes under it part way through.
use super::{
    home_remove::{entry, failed, later, remove_as, tree},
    *,
};
use crate::cleanup::{
    home::Scope,
    remove::{Error as RemoveError, HomeRemoveError},
};
use std::{ffi::OsStr, os::unix::fs::symlink, time::Duration};

fn euid() -> u32 {
    rustix::process::geteuid().as_raw()
}

/// What stopped `result`: a change found before anything went, or part
/// way through, which then says so.
fn stopped_by(result: Result<(), Reason>) -> Changed {
    match result {
        Err(Reason::Changed(changed)) => changed,
        Err(Reason::Failed(RemoveError::Home(HomeRemoveError::Stopped { changed, .. }))) => changed,
        other => panic!("not stopped by a change: {other:?}"),
    }
}

/// A cache holding `sub/` with a file, plus files beside it.
fn cache(root: &Path) -> PathBuf {
    let cache = root.join("cache");
    for path in ["sub/inner/file", "sub/file", "a", "z"] {
        touch(&cache, path);
    }
    cache
}

#[test]
fn a_folder_swapped_for_a_link_part_way_is_never_followed() {
    let tree = tree();
    let cache = cache(&tree.root);
    let moved = tree.root.join("moved");
    let mut swapped = false;
    let result = remove_as(
        &entry(&tree.root, &cache, Scope::Whole),
        later(),
        euid(),
        &mut |name: &OsStr| {
            if name == "sub" && !swapped {
                fs::rename(cache.join("sub"), &moved).unwrap();
                symlink(&tree.outside, cache.join("sub")).unwrap();
                swapped = true;
            }
        },
    );
    assert!(swapped);
    assert_eq!(stopped_by(result), Changed::Link);
    assert!(tree.outside.join("keep").is_file());
    assert!(moved.join("inner/file").is_file() && moved.join("file").is_file());
}

#[test]
fn a_folder_swapped_for_another_folder_part_way_is_left_alone() {
    let tree = tree();
    let cache = cache(&tree.root);
    let moved = tree.root.join("moved");
    let mut swapped = false;
    let result = remove_as(
        &entry(&tree.root, &cache, Scope::Whole),
        later(),
        euid(),
        &mut |name: &OsStr| {
            if name == "sub" && !swapped {
                fs::rename(cache.join("sub"), &moved).unwrap();
                fs::rename(&tree.outside, cache.join("sub")).unwrap();
                swapped = true;
            }
        },
    );
    assert_eq!(stopped_by(result), Changed::Moved);
    assert!(cache.join("sub/keep").is_file());
    assert!(moved.join("inner/file").is_file());
}

#[test]
fn a_file_swapped_for_a_link_part_way_goes_without_its_target() {
    let tree = tree();
    let cache = cache(&tree.root);
    let result = remove_as(
        &entry(&tree.root, &cache, Scope::Whole),
        later(),
        euid(),
        &mut |name: &OsStr| {
            if name == "a" {
                fs::remove_file(cache.join("a")).unwrap();
                symlink(tree.outside.join("keep"), cache.join("a")).unwrap();
            }
        },
    );
    assert!(result.is_ok(), "{result:?}");
    assert!(!cache.exists());
    assert!(tree.outside.join("keep").is_file());
}

#[test]
fn a_temp_tree_made_new_between_its_check_and_its_removal_stops() {
    let tree = tree();
    let temp = cache(&tree.root);
    let mut seen = 0;
    let result = remove_as(
        &entry(&tree.root, &temp, Scope::Temp),
        later(),
        euid(),
        &mut |name: &OsStr| {
            // The second time is the removing pass.
            if name == "sub" {
                seen += 1;
                if seen == 2 {
                    fs::File::open(temp.join("sub/file"))
                        .unwrap()
                        .set_modified(later() + Duration::from_secs(86_400))
                        .unwrap();
                }
            }
        },
    );
    assert_eq!(seen, 2);
    assert_eq!(stopped_by(result), Changed::NotOld);
    assert!(temp.join("sub/file").is_file());
}

#[test]
fn a_change_found_after_something_went_says_the_removal_stopped_part_way() {
    let tree = tree();
    let temp = tree.root.join("flat");
    let names = ["f1", "f2", "f3"];
    for name in names {
        touch(&temp, name);
    }
    let mut calls = 0;
    let result = remove_as(
        &entry(&tree.root, &temp, Scope::Temp),
        later(),
        euid(),
        &mut |name: &OsStr| {
            calls += 1;
            // The check pass hears all three; the first file the removing
            // pass hears goes, and the others turn new.
            if calls == names.len() + 1 {
                for other in names.iter().filter(|other| name != **other) {
                    fs::File::open(temp.join(other))
                        .unwrap()
                        .set_modified(later() + Duration::from_secs(86_400))
                        .unwrap();
                }
            }
        },
    );
    let error = failed(result);
    assert!(
        matches!(
            &error,
            HomeRemoveError::Stopped { changed: Changed::NotOld, path } if *path == temp
        ),
        "{error:?}"
    );
    assert!(
        error.to_string().contains("within the last week"),
        "{error}"
    );
    assert_eq!(fs::read_dir(&temp).unwrap().count(), 2);
}

#[test]
fn another_link_to_an_unlinked_file_made_fresh_since_is_refused() {
    let tree = tree();
    let temp = tree.root.join("build");
    touch(&temp, "one/file");
    fs::hard_link(temp.join("one/file"), temp.join("one/link")).unwrap();
    let mut calls = 0;
    let result = remove_as(
        &entry(&tree.root, &temp, Scope::Temp),
        later(),
        euid(),
        &mut |_: &OsStr| {
            calls += 1;
            // The check pass hears `one` and both links; the removing pass
            // hears `one`, then the first link, which still goes.
            if calls == 5 {
                fs::File::open(temp.join("one/file"))
                    .unwrap()
                    .set_modified(later() + Duration::from_secs(86_400))
                    .unwrap();
            }
        },
    );
    assert_eq!(calls, 5);
    assert_eq!(stopped_by(result), Changed::NotOld);
    assert_eq!(fs::read_dir(temp.join("one")).unwrap().count(), 1);
}
