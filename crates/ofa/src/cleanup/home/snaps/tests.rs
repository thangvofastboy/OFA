#![allow(clippy::unwrap_used)]
use super::*;
use std::os::unix::fs::symlink;

/// A machine root and a user's snap folder in a private temp directory.
struct Machine {
    root: PathBuf,
    snaps: PathBuf,
    _temp: tempfile::TempDir,
}

fn machine() -> Machine {
    let temp = crate::test_tempdir::private_tempdir().unwrap();
    let root = temp.path().join("root");
    let snaps = temp.path().join("home/snap");
    fs::create_dir_all(&root).unwrap();
    fs::create_dir_all(&snaps).unwrap();
    Machine {
        root,
        snaps,
        _temp: temp,
    }
}

impl Machine {
    /// Revision `revision` of `name` mounted under `dir`.
    fn mount(&self, dir: &str, name: &str, revision: &str) {
        fs::create_dir_all(under(&self.root, dir).join(name).join(revision)).unwrap();
    }

    /// The user's data of `name` at each of `revisions`, with `current`
    /// pointing at `current` and a `common` folder; each with a `.cache`.
    fn data(&self, name: &str, revisions: &[&str], current: Option<&str>) {
        let app = self.snaps.join(name);
        for part in revisions.iter().chain(&["common"]) {
            let cache = app.join(part).join(".cache");
            fs::create_dir_all(&cache).unwrap();
            fs::write(cache.join("a"), b"x").unwrap();
        }
        if let Some(current) = current {
            symlink(current, app.join("current")).unwrap();
        }
    }

    fn names(&self, which: SnapFind) -> Vec<String> {
        find(which, &self.snaps, &self.root)
            .into_iter()
            .map(|(_, name)| name)
            .collect()
    }
}

#[test]
fn a_revision_is_offered_only_when_snapd_no_longer_mounts_it() {
    let machine = machine();
    machine.mount("/snap", "code", "290");
    machine.data("code", &["285", "290"], Some("290"));
    assert_eq!(machine.names(SnapFind::OldRevisions), ["code/285"]);
    let found = find(SnapFind::OldRevisions, &machine.snaps, &machine.root);
    assert_eq!(found[0].0, machine.snaps.join("code/285"));
    // Mounted again, under the other mount folder.
    machine.mount("/var/lib/snapd/snap", "code", "285");
    assert!(machine.names(SnapFind::OldRevisions).is_empty());
}

#[test]
fn the_current_revision_common_and_a_snap_without_current_are_kept() {
    let machine = machine();
    machine.mount("/snap", "app", "1");
    machine.mount("/snap", "bare", "1");
    // `current` names a revision that is not mounted: still kept.
    machine.data("app", &["7", "8"], Some("8"));
    machine.data("bare", &["2"], None);
    assert_eq!(machine.names(SnapFind::OldRevisions), ["app/7"]);
}

#[test]
fn a_removed_snap_or_an_invalid_name_or_revision_is_not_offered() {
    let machine = machine();
    machine.mount("/snap", "Bad_Name", "1");
    machine.mount("/snap", "ok", "1");
    machine.data("gone", &["3"], Some("1"));
    machine.data("Bad_Name", &["3"], Some("1"));
    machine.data("ok", &["3", "x9", "1.2", "latest"], Some("1"));
    assert_eq!(machine.names(SnapFind::OldRevisions), ["ok/3", "ok/x9"]);
}

#[test]
fn a_linked_revision_is_not_offered() {
    let machine = machine();
    machine.mount("/snap", "app", "1");
    machine.data("app", &["1"], Some("1"));
    fs::create_dir(machine.snaps.join("elsewhere")).unwrap();
    symlink(machine.snaps.join("elsewhere"), machine.snaps.join("app/5")).unwrap();
    assert!(machine.names(SnapFind::OldRevisions).is_empty());
}

#[test]
fn caches_are_common_and_each_mounted_revisions() {
    let machine = machine();
    machine.mount("/snap", "code", "290");
    machine.data("code", &["285", "290"], Some("290"));
    let found = find(SnapFind::Caches, &machine.snaps, &machine.root);
    assert_eq!(
        found,
        [
            (
                machine.snaps.join("code/common/.cache"),
                "code/common".to_owned()
            ),
            (machine.snaps.join("code/290/.cache"), "code/290".to_owned()),
        ]
    );
}

#[test]
fn the_precheck_reads_the_same_rule_from_the_path() {
    let machine = machine();
    machine.mount("/snap", "code", "290");
    machine.data("code", &["285", "290"], Some("290"));
    let path = |revision: &str| machine.snaps.join("code").join(revision);
    assert!(revision_unused(&machine.root, &path("285")));
    assert!(!revision_unused(&machine.root, &path("290")));
    assert!(!revision_unused(&machine.root, &path("common")));
    assert!(!revision_unused(
        &machine.root,
        &machine.snaps.join("Bad/285")
    ));
    machine.mount("/snap", "code", "285");
    assert!(!revision_unused(&machine.root, &path("285")));
}
