//! Ignored files a build can make again do not keep a merged checkout, but
//! ignored files only this checkout has (an `.env`, a local database) do.

use super::*;

#[test]
fn rebuildable_caches_do_not_count_as_kept_files() {
    let status = "!! target/\n!! node_modules/\n!! app/build/\n!! src/__pycache__/\n";
    assert!(!keeps_ignored_files(status));
    assert!(!keeps_ignored_files(""));
}

#[test]
fn other_ignored_files_are_kept_files() {
    assert!(keeps_ignored_files("!! target/\n!! .env\n"));
    assert!(keeps_ignored_files("!! data/local.db\n"));
    // Only ignored entries count; untracked ones are `dirty` already.
    assert!(!keeps_ignored_files("?? notes.txt\n"));
}

#[test]
fn ignored_files_keep_the_checkout_even_when_focused() {
    let snapshot = snapshot();
    let candidate = candidate(&snapshot, 4);
    let kept = Report {
        ignored: true,
        ..clean()
    };
    for focused in [false, true] {
        assert_eq!(
            decide(&candidate, &kept, &snapshot.workspaces[4], focused),
            Err(Skip::IgnoredFiles)
        );
    }
}
