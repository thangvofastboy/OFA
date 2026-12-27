//! What a phone and `ofa cleanup status` read of a removal on an SSH
//! device: what it may already have removed is listed on its own, first,
//! and one cap bounds it and what stayed together.
use super::*;
use crate::cleanup::{Freed, MAX_STAYED, Stayed};
use crate::window::cleanup_drawer::report::RunReport;
use removal::Summary;

fn items(prefix: &str, count: usize) -> Vec<(String, String)> {
    (0..count)
        .map(|n| (format!("{prefix}{n}"), "why".to_owned()))
        .collect()
}

#[test]
fn unconfirmed_items_are_read_apart_from_what_stayed() {
    let mut summary = Summary::new(
        Freed::default(),
        RunReport::default(),
        items("left", 1),
        Vec::new(),
    );
    summary.unconfirmed = items("gone", 2);
    let read = summary.run_summary(None);
    let names = |list: &[Stayed]| -> Vec<String> {
        list.iter().map(|stayed| stayed.name.clone()).collect()
    };
    assert_eq!(names(&read.unconfirmed), ["gone0", "gone1"]);
    assert_eq!(names(&read.skipped), ["left0"]);
    assert_eq!((read.more_skipped, read.more_unconfirmed), (0, 0));
}

#[test]
fn one_cap_bounds_unconfirmed_and_stayed_items_together() {
    let mut summary = Summary::new(
        Freed::default(),
        RunReport::default(),
        items("left", MAX_STAYED),
        Vec::new(),
    );
    summary.unconfirmed = items("gone", MAX_STAYED - 1);
    let read = summary.run_summary(None);
    assert_eq!(read.unconfirmed.len(), MAX_STAYED - 1);
    assert_eq!(read.skipped.len(), 1);
    assert_eq!(read.more_skipped, MAX_STAYED - 1);
    summary.unconfirmed = items("gone", MAX_STAYED + 3);
    let read = summary.run_summary(None);
    assert_eq!(read.unconfirmed.len(), MAX_STAYED);
    assert_eq!(read.more_unconfirmed, 3);
    assert!(read.skipped.is_empty());
    assert_eq!(read.more_skipped, MAX_STAYED);
}
