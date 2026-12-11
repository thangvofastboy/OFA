// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86:
// crates/sheprd-remote-control/src/control/favorites/tests.rs.
// Changes: a new boot drops every pane of its host; the store's file and host keys are tested too.
#![allow(clippy::unwrap_used)]
use super::*;

fn star(pane: &str) -> Change {
    Change {
        pane: pane.into(),
        favorite: true,
    }
}

fn unstar(pane: &str) -> Change {
    Change {
        pane: pane.into(),
        favorite: false,
    }
}

fn panes(favorites: &Favorites) -> Vec<&str> {
    favorites.panes.iter().map(String::as_str).collect()
}

#[test]
fn a_change_names_one_pane_so_others_stand() {
    let favorites = Favorites::default()
        .changed(&star("p1"))
        .unwrap()
        .changed(&star("p2"))
        .unwrap();
    assert_eq!(panes(&favorites), ["p1", "p2"]);
    assert!(favorites.contains("p1"));

    let favorites = favorites.changed(&unstar("p1")).unwrap();
    assert_eq!(panes(&favorites), ["p2"]);
    assert!(!favorites.contains("p1"));
    assert_eq!(
        favorites.clone().changed(&unstar("p1")).unwrap(),
        favorites,
        "unstarring twice changes nothing"
    );
}

#[test]
fn starring_again_makes_it_the_newest() {
    let favorites = Favorites::default()
        .changed(&star("p1"))
        .unwrap()
        .changed(&star("p2"))
        .unwrap()
        .changed(&star("p1"))
        .unwrap();
    assert_eq!(panes(&favorites), ["p2", "p1"]);
}

#[test]
fn panes_that_are_not_ids_are_refused() {
    for pane in ["", "  ", "a\nb", &"p".repeat(MAX_ID_BYTES + 1)] {
        assert_eq!(Favorites::default().changed(&star(pane)), None, "{pane:?}");
    }
    assert!(
        Favorites::default()
            .changed(&star(&"p".repeat(MAX_ID_BYTES)))
            .is_some()
    );
}

#[test]
fn past_the_bound_the_oldest_go() {
    let mut favorites = Favorites::default();
    for index in 0..=MAX_FAVORITES {
        favorites = favorites.changed(&star(&format!("p{index}"))).unwrap();
    }
    assert_eq!(favorites.panes.len(), MAX_FAVORITES);
    assert!(!favorites.contains("p0"));
    assert!(favorites.contains(&format!("p{MAX_FAVORITES}")));
}

#[test]
fn a_saved_copy_is_bounded_keeping_the_newest() {
    let saved = Favorites {
        boot: None,
        panes: vec!["a".into(), "".into(), "b".into(), "a".into()],
    };
    assert_eq!(panes(&saved.bounded()), ["b", "a"]);
}

#[test]
fn a_new_boot_drops_the_panes_of_the_old_one() {
    let mut favorites = Favorites {
        boot: None,
        panes: vec!["p1".into(), "p2".into()],
    };
    assert!(favorites.follow_boot("boot-1"), "the first boot is adopted");
    assert_eq!(favorites.panes.len(), 2, "and drops nothing");
    assert!(!favorites.follow_boot("boot-1"));
    assert!(!favorites.follow_boot(""), "an unknown boot is no restart");

    assert!(favorites.follow_boot("boot-2"));
    assert!(favorites.panes.is_empty());
    assert_eq!(favorites.boot.as_deref(), Some("boot-2"));
}

#[test]
fn the_store_keeps_hosts_apart_and_follows_each_boot() {
    let mut store = AgentFavorites::default();
    assert!(store.apply("local", "boot-1", &star("p1")));
    assert!(store.apply("ssh-box", "boot-9", &star("p1")));
    assert!(store.sets.contains("local", "p1"));
    assert!(store.sets.contains("ssh-box", "p1"));
    assert!(!store.apply("local", "boot-1", &star("a\u{7}")));
    assert!(!store.apply("", "boot-1", &star("p2")));

    // A star made under a new boot drops the old boot's stars first.
    assert!(store.apply("local", "boot-2", &star("p2")));
    assert_eq!(store.sets.panes("local"), ["p2"]);
    assert_eq!(store.sets.panes("ssh-box"), ["p1"]);

    // Unstarring the last one forgets the host.
    assert!(store.apply("local", "boot-2", &unstar("p2")));
    assert!(store.sets.panes("local").is_empty());
    assert!(!store.sets.hosts.contains_key("local"));
    assert!(store.sets.any());
}

#[test]
fn too_many_hosts_are_refused() {
    let mut store = AgentFavorites::default();
    for index in 0..MAX_HOSTS {
        assert!(store.apply(&format!("host-{index}"), "boot", &star("p1")));
    }
    assert!(!store.apply("one-more", "boot", &star("p1")));
    assert!(
        store.apply("host-0", "boot", &star("p2")),
        "a known host still changes"
    );
}

#[test]
fn favorites_survive_a_restart_of_the_app() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE);
    let mut store = AgentFavorites::at(Some(path.clone()));
    assert!(store.apply("local", "boot-1", &star("p3")));
    assert!(store.apply("local", "boot-1", &star("p4")));
    store.finish();

    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(r#""endpoints":{"local":{"boot":"boot-1","panes":["p3","p4"]}}"#));
    let restored = AgentFavorites::at(Some(path));
    assert_eq!(restored.sets.panes("local"), ["p3", "p4"]);
}

#[test]
fn a_damaged_or_missing_file_keeps_none() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE);
    assert!(!AgentFavorites::at(Some(path.clone())).sets.any());
    std::fs::write(&path, b"{\"endpoints\": [").unwrap();
    assert!(!AgentFavorites::at(Some(path.clone())).sets.any());
    std::fs::write(
        &path,
        br#"{"endpoints":{"local":{"panes":["p1","","p1"]},"":{"panes":["p2"]},"empty":{"panes":[]}}}"#,
    )
    .unwrap();
    let restored = AgentFavorites::at(Some(path));
    assert_eq!(restored.sets.panes("local"), ["p1"]);
    assert_eq!(
        restored.sets.hosts.len(),
        1,
        "blank hosts and empty sets are dropped"
    );
}

#[test]
fn the_sidebar_fixture_reads_as_starred() {
    let sets = Sets::starred(&[("local", &["p1"])]);
    assert!(sets.contains("local", "p1"));
    assert!(!sets.contains("other", "p1"));
}
