use super::{base, joined, parent};

#[test]
fn names_are_placed_beside_or_inside_the_row() {
    assert_eq!(joined("", " new.rs "), "new.rs");
    assert_eq!(joined("src/view", "a.rs"), "src/view/a.rs");
    assert_eq!(parent("src/view/a.rs"), "src/view");
    assert_eq!(parent("a.rs"), "");
    assert_eq!(base("src/view/a.rs"), "a.rs");
    assert_eq!(base("a.rs"), "a.rs");
}
