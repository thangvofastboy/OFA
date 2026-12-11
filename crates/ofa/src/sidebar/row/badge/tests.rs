#![allow(clippy::unwrap_used)]
use super::{Counts, PrBadge, RowBadge, compact};

mod queue;

#[test]
fn working_tree_counts_show_only_when_lines_changed() {
    assert!(Counts::of(0, 0).is_none());
    let counts = Counts::of(1_500, 2).unwrap();
    assert_eq!(counts.additions, format!("+{}", compact(1_500)));
    assert_eq!(counts.deletions, "-2");
}

#[test]
fn a_pull_requests_counts_win_over_the_working_trees() {
    let badge = RowBadge::new(None, true, false, false, Counts::of(4, 1)).unwrap();
    assert_eq!(badge.counts().unwrap().additions, "+4");
    // A clean row never shows working tree counts.
    assert!(
        RowBadge::new(None, false, false, true, Counts::of(4, 1))
            .unwrap()
            .counts()
            .is_none()
    );
    let pr = PrBadge {
        number: "#7".into(),
        color: 0,
        additions: "+9".into(),
        deletions: "-0".into(),
    };
    let badge = RowBadge::new(Some(pr), true, false, false, Counts::of(4, 1)).unwrap();
    assert_eq!(badge.counts().unwrap().additions, "+9");
}
