//! Which way an inexact size may be off, as the overview tells it.
use super::*;
use crate::cleanup::{HomeEntry, HomeScope, ItemKind, SystemEntry, fixtures::FileId};

fn report() -> Report {
    Report {
        caches: Default::default(),
        docker: Docker::Unavailable(Unavailable::NotInstalled),
        home: Default::default(),
        system: Default::default(),
        worktrees: Default::default(),
    }
}

fn home(size: CacheSize) -> HomeEntry {
    let id = FileId { dev: 1, ino: 2 };
    HomeEntry {
        id,
        kind: ItemKind::DevCache,
        name: "npm".into(),
        path: PathBuf::from("/home/u/.npm"),
        root: PathBuf::from("/home/u"),
        root_id: id,
        scope: HomeScope::Whole,
        size,
        ticked: true,
    }
}

#[test]
fn the_journal_alone_is_an_upper_bound_not_a_lower_one() {
    let mut found = report();
    found.system.found = vec![SystemEntry::Journal(5)];
    let total = Overview::new(&found, &[]).system.total.unwrap();
    assert!(total.up_to);
    assert!(!total.at_least);
}

#[test]
fn an_exact_home_entry_is_an_upper_bound_and_a_partial_one_a_lower_bound() {
    let mut found = report();
    found.home.found = vec![home(CacheSize::Exact(5))];
    let total = Overview::new(&found, &[]).home.total.unwrap();
    assert!(total.up_to && !total.at_least);

    found.home.found = vec![home(CacheSize::AtLeast(5))];
    let total = Overview::new(&found, &[]).home.total.unwrap();
    assert!(total.at_least && !total.up_to);
}

#[test]
fn up_to_is_left_out_of_the_json_while_false() {
    let exact = serde_json::to_value(Total {
        at_least: false,
        bytes: 1,
        up_to: false,
    })
    .unwrap();
    assert_eq!(exact, serde_json::json!({"at_least": false, "bytes": 1}));
    let bound = serde_json::to_value(Total {
        at_least: false,
        bytes: 1,
        up_to: true,
    })
    .unwrap();
    assert_eq!(bound["up_to"], true);
    // An older app's reply, without the key, still decodes.
    let old: Total =
        serde_json::from_value(serde_json::json!({"at_least": true, "bytes": 2})).unwrap();
    assert!(!old.up_to);
}
