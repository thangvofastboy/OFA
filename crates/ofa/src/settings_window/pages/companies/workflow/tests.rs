use super::*;
use core::prelude::v1::test;

#[test]
fn initials_take_the_first_two_words() {
    assert_eq!(initials("Ada Lovelace"), "AL");
    assert_eq!(initials("bob"), "B");
    assert_eq!(initials("  "), "");
    assert_eq!(initials("Anh Thơ Nguyễn"), "AT");
}
