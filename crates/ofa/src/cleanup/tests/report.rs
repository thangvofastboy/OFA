use super::*;
use crate::cleanup::{
    Item, Kind, Unavailable,
    docker::{DockerItems, Image},
    fixtures,
    report::{Group, RunSpace, freed_by_group},
};
use crate::disks::Mount;
use std::path::PathBuf;

fn items() -> Vec<Item> {
    let cache = |path: &str, size| fixtures::Cache {
        kind: Kind::Cargo,
        path: path.into(),
        root: "/r".into(),
        size: CacheSize::Exact(size),
    };
    let report = Report {
        caches: crate::cleanup::caches::Caches {
            found: vec![cache("/r/a/target", 40), cache("/r/b/target", 2)],
            ..Default::default()
        },
        docker: Docker::Local {
            host: "h".into(),
            items: DockerItems {
                images: vec![
                    Image {
                        id: "sha256:aa".into(),
                        size: Some(100),
                    },
                    Image {
                        id: "sha256:bb".into(),
                        size: None,
                    },
                ],
                ..DockerItems::default()
            },
        },
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    };
    report.items()
}

#[test]
fn freed_is_summed_per_group() {
    let by_group = freed_by_group(&items());
    let caches = by_group
        .iter()
        .find(|(g, _)| *g == Group::Caches)
        .unwrap()
        .1;
    assert_eq!((caches.bytes, caches.exact), (42, true));
    let docker = by_group
        .iter()
        .find(|(g, _)| *g == Group::Docker)
        .unwrap()
        .1;
    // An image of unknown size adds nothing and makes the sum inexact.
    assert_eq!((docker.bytes, docker.exact), (100, false));
    assert_eq!(by_group.len(), 2);
}

#[test]
fn nothing_removed_lists_no_group() {
    assert!(freed_by_group(&[]).is_empty());
}

fn mount(point: &str, available: u64) -> Mount {
    Mount {
        available,
        file_system: "ext4".into(),
        mount_point: PathBuf::from(point),
        name: point.to_owned(),
        total: 1000,
    }
}

fn run_space(before: Vec<Mount>, after: Vec<Mount>) -> RunSpace {
    let space = RunSpace::default();
    space.before.set(before);
    space.after.set(after);
    space
}

#[test]
fn changes_pair_mounts_seen_both_times() {
    let space = run_space(
        vec![mount("/", 100), mount("/home", 500)],
        vec![mount("/", 160), mount("/home", 450)],
    );
    let gained: Vec<i128> = space.changes().iter().map(|c| c.gained()).collect();
    assert_eq!(gained, [60, -50]);
}

#[test]
fn a_mount_missing_afterwards_is_left_out() {
    let space = run_space(
        vec![mount("/", 100), mount("/mnt", 5)],
        vec![mount("/", 100)],
    );
    assert_eq!(space.changes().len(), 1);
}

#[test]
fn nothing_is_reported_while_a_read_is_pending() {
    let pending = RunSpace::default();
    assert!(pending.changes().is_empty());
    pending.before.set(vec![mount("/", 1)]);
    assert!(pending.changes().is_empty());
}

#[test]
fn a_worktree_group_is_never_exact() {
    let mut report = Report {
        caches: Default::default(),
        docker: Docker::Unavailable(Unavailable::NotInstalled),
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    };
    report.worktrees.prune.push(fixtures::Prune {
        entries: vec!["gone".into()],
        repo: "/r".into(),
    });
    let by_group = freed_by_group(&report.items());
    assert_eq!(by_group.len(), 1);
    assert_eq!(by_group[0].0, Group::Worktrees);
    assert!(!by_group[0].1.exact);
}
