#![allow(clippy::unwrap_used, clippy::expect_used)]
use super::*;
use core::prelude::v1::test;

#[test]
fn records_and_deduplicates_entries() {
    let mut history = ClipboardHistory::default();
    assert_eq!(history.total_count(), 0);

    let entry1 = history.record("cargo check").unwrap();
    assert_eq!(entry1.text, "cargo check");
    assert!(!entry1.bookmarked);

    history.record("git status");
    assert_eq!(history.total_count(), 2);
    assert_eq!(history.entries()[0].text, "git status");

    // Deduplicate: recording "cargo check" again brings it to top
    history.record("cargo check");
    assert_eq!(history.total_count(), 2);
    assert_eq!(history.entries()[0].text, "cargo check");
}

#[test]
fn toggles_and_preserves_bookmarks() {
    let mut history = ClipboardHistory::default();
    history.record("important api key payload");
    let id = history.entries()[0].id.clone();

    assert_eq!(history.bookmarked_count(), 0);
    assert_eq!(history.toggle_bookmark(&id), Some(true));
    assert_eq!(history.bookmarked_count(), 1);

    // Re-recording same text keeps bookmark intact
    history.record("important api key payload");
    assert_eq!(history.bookmarked_count(), 1);
    assert!(history.entries()[0].bookmarked);

    assert_eq!(history.toggle_bookmark(&id), Some(false));
    assert_eq!(history.bookmarked_count(), 0);
}

#[test]
fn capacity_prunes_only_unbookmarked_entries() {
    let mut history = ClipboardHistory::new(ClipboardConfig {
        max_items: 2,
        auto_prune: true,
    });

    history.record("item 1");
    let id1 = history.entries()[0].id.clone();
    history.set_bookmark(&id1, true); // Bookmarked

    history.record("item 2");
    history.record("item 3"); // Over capacity of 2

    assert_eq!(history.total_count(), 2);
    // Item 1 is bookmarked, so it must survive pruning!
    assert!(history.entries().iter().any(|e| e.text == "item 1"));
    assert!(history.entries().iter().any(|e| e.text == "item 3"));
    // Item 2 was unbookmarked, so it was pruned
    assert!(!history.entries().iter().any(|e| e.text == "item 2"));
}

#[test]
fn clear_unbookmarked_purges_only_non_favorites() {
    let mut history = ClipboardHistory::default();
    history.record("temp 1");
    history.record("pinned 1");
    let pinned_id = history.entries()[0].id.clone();
    history.set_bookmark(&pinned_id, true);

    history.record("temp 2");
    history.record("temp 3");

    assert_eq!(history.total_count(), 4);
    assert_eq!(history.bookmarked_count(), 1);
    assert_eq!(history.unbookmarked_count(), 3);

    let removed = history.clear_unbookmarked();
    assert_eq!(removed, 3);
    assert_eq!(history.total_count(), 1);
    assert_eq!(history.entries()[0].text, "pinned 1");
    assert!(history.entries()[0].bookmarked);
}

#[test]
fn search_filters_by_content() {
    let mut history = ClipboardHistory::default();
    history.record("docker run -p 8080:8080 nginx");
    history.record("curl http://localhost:8080");
    history.record("git rebase -i HEAD~3");

    let results = history.search("8080");
    assert_eq!(results.len(), 2);

    let results_git = history.search("rebase");
    assert_eq!(results_git.len(), 1);
}
