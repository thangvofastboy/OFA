//! Coming back resets the old checkout only while it is still on the branch
//! the work left from; switched to another branch since, it is left alone.

use super::*;

#[test]
fn a_checkout_switched_to_another_branch_is_not_reclaimed() {
    let fx = fixture();
    let host = Host::new(&ConnectTarget::Local).unwrap();
    let cancelled = AtomicBool::new(false);
    let dest_key = key(&fx.destination);
    let forward = carry(&host, &fx.checkout, &dest_key, "feature", "forward");
    advance_branch(&host, &dest_key, "feature", &forward, &cancelled).unwrap();
    let moved = fx.destination.parent().unwrap().join("moved");
    git(
        &fx.destination,
        &["worktree", "add", "-q", moved.to_str().unwrap(), "feature"],
    );
    restore(&host, moved.to_str().unwrap(), &forward, &cancelled).unwrap();
    git(&moved, &["add", "-A"]);
    git(&moved, &["commit", "-q", "-m", "more work"]);

    // The user moved the old checkout on to other work meanwhile.
    git(&fx.checkout, &["checkout", "-q", "-b", "other"]);
    write(&fx.checkout.join("mine.txt"), b"keep me\n");
    let other = git(&fx.checkout, &["rev-parse", "HEAD"]);

    let back = carry(&host, &moved, &key(&fx.source), "feature", "back");
    let result = reclaim(
        &host,
        fx.checkout.to_str().unwrap(),
        "feature",
        &back,
        "refs/herdr-teleport/backup/guard",
        &cancelled,
    );
    assert!(
        result.is_err(),
        "a checkout on another branch was reclaimed"
    );
    assert_eq!(
        git(&fx.checkout, &["rev-parse", "--abbrev-ref", "HEAD"]).trim(),
        "other"
    );
    assert_eq!(git(&fx.checkout, &["rev-parse", "HEAD"]), other);
    assert!(
        fx.checkout.join("mine.txt").exists(),
        "uncommitted work was touched"
    );
}
