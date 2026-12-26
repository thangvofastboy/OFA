//! An SSH device's items take the paths local ones do: the AI pick may take
//! a dev cache no program uses and the Docker leftovers, and the report
//! counts them in the groups of their local twins.
use crate::cleanup::{
    FreedGroup, ItemKind, RemoteItem, Target, ai_pick::is_safe_auto, fixtures::FileId, remove::Item,
};

fn dev_cache(busy: bool) -> RemoteItem {
    RemoteItem::DevCache {
        busy,
        file: FileId { dev: 1, ino: 2 },
        kib: 8,
        path: "/home/u/.cache/pip".into(),
        row: "pip",
    }
}

fn image() -> RemoteItem {
    RemoteItem::Image {
        id: format!("sha256:{}", "b".repeat(64)),
        kib: 4,
    }
}

fn target(item: RemoteItem) -> Target {
    Item::remote(item).target().clone()
}

#[test]
fn the_ai_pick_takes_a_quiet_dev_cache_and_the_docker_leftovers() {
    assert!(is_safe_auto(&target(dev_cache(false)), false));
    assert!(is_safe_auto(&target(image()), false));
    assert!(is_safe_auto(
        &target(RemoteItem::BuildCache { kib: 1 }),
        false
    ));
}

#[test]
fn the_ai_pick_never_takes_a_dev_cache_in_use_or_anything_open() {
    assert!(!is_safe_auto(&target(dev_cache(true)), false));
    for item in [dev_cache(false), image(), RemoteItem::BuildCache { kib: 1 }] {
        assert!(!is_safe_auto(&target(item), true));
    }
}

#[test]
fn remote_items_count_in_the_groups_of_their_local_twins() {
    assert_eq!(ItemKind::of(&target(dev_cache(false))), ItemKind::DevCache);
    assert_eq!(ItemKind::of(&target(image())), ItemKind::Image);
    assert_eq!(
        ItemKind::of(&target(RemoteItem::BuildCache { kib: 1 })),
        ItemKind::BuildCache
    );
    assert_eq!(
        FreedGroup::of(&target(dev_cache(true))),
        FreedGroup::DevCaches
    );
    assert_eq!(FreedGroup::of(&target(image())), FreedGroup::Docker);
    assert_eq!(
        FreedGroup::of(&target(RemoteItem::BuildCache { kib: 1 })),
        FreedGroup::Docker
    );
}

#[test]
fn an_automatic_run_may_take_what_the_ai_pick_may() {
    // Automatic runs on SSH devices come later; the rule is already the pick's.
    assert!(crate::cleanup::auto::allowed(
        &target(dev_cache(false)),
        false
    ));
    assert!(crate::cleanup::auto::allowed(&target(image()), false));
    assert!(!crate::cleanup::auto::allowed(
        &target(dev_cache(true)),
        false
    ));
}
