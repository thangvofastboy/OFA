use super::*;
use crate::cleanup::{
    Freed, Item, ItemKind, Kind, Outcome, SystemPart,
    docker::{DockerItems, Image},
    fixtures,
    report::{FreedByGroup, Group, RunSpace},
};
use crate::disks::Mount;
use std::path::PathBuf;

fn items() -> Vec<Item> {
    let cache = |path: &str, size| fixtures::Cache {
        busy: false,
        kind: Kind::Cargo,
        outside_repo: false,
        path: path.into(),
        root: "/r".into(),
        size: CacheSize::Exact(size),
        walked: false,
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

fn exact(bytes: u64) -> Freed {
    Freed {
        bytes,
        ..Freed::default()
    }
}

#[test]
fn freed_is_summed_per_group_as_measured() {
    let items = items();
    let mut outcome = Outcome::default();
    for item in items.iter().take(2) {
        outcome.record(item.clone(), exact(20));
    }
    outcome.record(items[2].clone(), Freed::of(ItemKind::Image, None));
    let by_group: Vec<(Group, Freed)> = outcome.by_group.iter().collect();
    assert_eq!(by_group[0], (Group::Caches, exact(40)));
    // An image of unknown size adds nothing and makes the sum a lower bound.
    assert_eq!(by_group[1].0, Group::Docker);
    assert!(by_group[1].1.at_least && !by_group[1].1.up_to);
    assert_eq!(outcome.freed.bytes, 40);
    assert_eq!(outcome.done.len(), 3);
}

#[test]
fn nothing_removed_lists_no_group() {
    assert_eq!(FreedByGroup::default().iter().count(), 0);
}

#[test]
fn every_group_is_listed_once_in_report_order() {
    let all: Vec<Group> = Group::all().collect();
    let mut sorted = all.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(all, sorted);
    for part in SystemPart::ALL {
        assert!(all.contains(&Group::System(*part)));
    }
}

#[test]
fn a_bound_follows_the_kind_and_a_measured_journal_is_exact() {
    use crate::cleanup::Size;
    let size = |bytes, exact| Some(Size { bytes, exact });
    let journal = Freed::of(ItemKind::Journal, size(50, true));
    assert!(journal.exact());
    let guessed = Freed::of(ItemKind::Journal, size(50, false));
    assert!(guessed.up_to && !guessed.at_least);
    let home = Freed::of(ItemKind::DevCache, size(5, true));
    assert!(home.up_to && !home.at_least);
    let partial = Freed::of(ItemKind::DevCache, size(5, false));
    assert!(partial.at_least && !partial.up_to);
    let mut both = home;
    both.add(partial);
    assert!(both.at_least && both.up_to && both.bytes == 10);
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
    let gained: Vec<i128> = space
        .changes()
        .unwrap()
        .iter()
        .map(|c| c.gained())
        .collect();
    assert_eq!(gained, [60, -50]);
}

#[test]
fn a_mount_missing_afterwards_is_left_out() {
    let space = run_space(
        vec![mount("/", 100), mount("/mnt", 5)],
        vec![mount("/", 100)],
    );
    assert_eq!(space.changes().unwrap().len(), 1);
}

#[test]
fn nothing_is_reported_while_a_read_is_pending() {
    let pending = RunSpace::default();
    assert!(pending.changes().is_none());
    pending.before.set(vec![mount("/", 1)]);
    assert!(pending.changes().is_none());
}
