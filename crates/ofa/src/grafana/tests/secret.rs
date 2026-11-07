use super::super::secret::valid;

#[test]
fn a_token_is_printable_and_of_a_sane_length() {
    assert!(valid("glsa_0123456789abcdef"));
    assert!(!valid("short"));
    assert!(!valid("has a space in it, not a token"));
    assert!(!valid(&"a".repeat(513)));
}
