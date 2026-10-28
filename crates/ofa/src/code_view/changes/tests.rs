#![allow(clippy::unwrap_used)]
use super::*;

#[test]
fn hunks_name_added_changed_and_deleted_lines() {
    let old = "a\nb\nc\nd\ne\n";
    assert_eq!(hunks(old, old).unwrap(), []);
    let added = hunks(old, "a\nb\nnew\nc\nd\ne\n").unwrap();
    assert_eq!(
        added,
        [Hunk {
            old: 2..2,
            new: 2..3
        }]
    );
    assert_eq!(added[0].mark(), Mark::Added);
    let changed = hunks(old, "a\nB\nc\nd\ne\n").unwrap();
    assert_eq!(
        changed,
        [Hunk {
            old: 1..2,
            new: 1..2
        }]
    );
    assert_eq!(changed[0].mark(), Mark::Modified);
    let deleted = hunks(old, "a\nb\ne\n").unwrap();
    assert_eq!(
        deleted,
        [Hunk {
            old: 2..4,
            new: 2..2
        }]
    );
    assert_eq!(deleted[0].mark(), Mark::Deleted);
    assert!(deleted[0].marks(2));
    let both = hunks(old, "x\nb\nc\nd\ne\ny\n").unwrap();
    assert_eq!(both.len(), 2);
}

#[test]
fn reverting_takes_the_committed_lines() {
    let base = "a\nb\nc";
    assert_eq!(old_text(base, &(1..3)), "b\nc");
    assert_eq!(old_text(base, &(5..6)), "");
}
