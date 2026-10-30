use super::*;
use core::prelude::v1::test;

#[test]
fn each_tab_keeps_its_size_and_the_base_is_not_stored() {
    let mut zoom = TabZoom::default();
    zoom.record("a", 18., 14.);
    zoom.record("b", 12., 14.);
    assert_eq!(zoom.size("a", 14.), 18.);
    assert_eq!(zoom.size("b", 14.), 12.);
    assert_eq!(zoom.size("c", 14.), 14.);
    zoom.record("a", 14., 14.);
    assert_eq!(zoom.sizes.len(), 1, "a tab back at the base is forgotten");
    for index in 0..CAPACITY + 3 {
        zoom.record(&format!("t{index}"), 20., 14.);
    }
    assert_eq!(zoom.sizes.len(), CAPACITY);
    assert_eq!(zoom.size("b", 14.), 14., "the oldest went first");
}
