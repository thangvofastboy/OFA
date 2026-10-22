use crate::assist::undo_checkpoint::*;
use core::prelude::v1::test;

#[test]
fn detects_destructive_commands_and_records_checkpoints() {
    let cp = inspect_destructive_command("rm -rf target/debug");
    assert!(cp.is_some());
    let checkpoint = cp.unwrap();
    assert_eq!(checkpoint.pattern, DestructivePattern::RecursiveDelete);
    assert!(checkpoint.advisory.contains("Recursively removes"));

    let cp_git = inspect_destructive_command("git reset --hard HEAD~1");
    assert!(cp_git.is_some());
    assert_eq!(cp_git.unwrap().pattern, DestructivePattern::HardGitReset);

    let cp_safe = inspect_destructive_command("cargo test --all");
    assert!(cp_safe.is_none());
}

#[test]
fn checkpoint_ring_bounds_entries() {
    let mut ring = CheckpointRing::new(2);
    assert!(ring.is_empty());

    let cp1 = inspect_destructive_command("rm -rf dir1").unwrap();
    let cp2 = inspect_destructive_command("rm -rf dir2").unwrap();
    let cp3 = inspect_destructive_command("rm -rf dir3").unwrap();

    ring.record(cp1);
    ring.record(cp2);
    assert_eq!(ring.len(), 2);

    ring.record(cp3.clone());
    assert_eq!(ring.len(), 2);
    assert_eq!(ring.latest().unwrap().command, cp3.command);
}
