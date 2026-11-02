use super::*;
use core::prelude::v1::test;

// The live percent is shared by every test, so these check the arithmetic.
#[test]
fn radii_scale_from_square_to_twice_as_round_and_no_further() {
    assert_eq!(at(CONTROL, DEFAULT_PERCENT), CONTROL);
    assert_eq!(at(PANEL, 0), 0.);
    assert_eq!(at(CONTROL, 150), CONTROL * 1.5);
    assert_eq!(at(SMALL, 999), SMALL * 2.);
}
