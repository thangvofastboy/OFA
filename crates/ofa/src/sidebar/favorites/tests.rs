use super::*;
use core::prelude::v1::test;

#[test]
fn a_heading_tops_the_favorites_and_a_rule_ends_them() {
    let mut marks = Marks::default();
    let painted: Vec<_> = [true, true, false, false]
        .into_iter()
        .map(|favorite| marks.next(favorite))
        .collect();
    assert_eq!(painted, [Some(Mark::Heading), None, Some(Mark::Rule), None]);

    let mut marks = Marks::default();
    assert_eq!(marks.next(false), None, "no favorites, no marks");
    assert_eq!(marks.next(false), None);
}
