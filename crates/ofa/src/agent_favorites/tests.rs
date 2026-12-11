#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn add_remove_and_boot_drop_behave_as_specified() {
    let mut store = AgentFavorites::default();
    assert!(!store.sets.is_favorite("local", "boot-1", "p1"));

    assert!(store.set_inner("local", "boot-1", "p1", true));
    assert!(store.set_inner("local", "boot-1", "p2", true));
    assert_eq!(store.sets.panes("local", "boot-1"), vec!["p1", "p2"]);

    // Removing one keeps the other.
    assert!(!store.set_inner("local", "boot-1", "p1", false));
    assert_eq!(store.sets.panes("local", "boot-1"), vec!["p2"]);

    // New boot clears stale panes for that endpoint.
    assert!(!store.sets.is_favorite("local", "boot-2", "p2"));
    assert!(store.set_inner("local", "boot-2", "p3", true));
    assert_eq!(store.sets.panes("local", "boot-2"), vec!["p3"]);
    assert_eq!(store.sets.panes("local", "boot-1"), Vec::<String>::new());
}

#[test]
fn enforces_pane_cap_and_persists_across_reload() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE);
    std::fs::write(&path, b"{broken").unwrap();
    let mut store = AgentFavorites::at(Some(path.clone()));
    assert!(store.sets.panes("local", "boot-1").is_empty());

    for idx in 0..=MAX_PANES_PER_ENDPOINT {
        store.set_inner("local", "boot-1", &format!("p{idx}"), true);
    }
    let panes = store.sets.panes("local", "boot-1");
    assert_eq!(panes.len(), MAX_PANES_PER_ENDPOINT);
    assert!(!panes.contains(&"p0".to_owned()));
    assert!(panes.contains(&format!("p{MAX_PANES_PER_ENDPOINT}")));
    store.finish();

    let reloaded = AgentFavorites::at(Some(path));
    assert_eq!(reloaded.sets.panes("local", "boot-1"), panes);
}
