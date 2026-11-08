use super::super::cli::{clean, no_current_context};

#[test]
fn a_missing_current_context_is_told_apart_from_a_failure() {
    assert!(no_current_context("error: current-context is not set\n"));
    assert!(!no_current_context(
        "error: You must be logged in to the server (Unauthorized)\n"
    ));
}

#[test]
fn a_complaint_is_one_bounded_line() {
    let said = format!("error: one\n  two\t three\n{}", "x".repeat(1_000));
    let cleaned = clean(&said);
    assert!(!cleaned.contains('\n') && !cleaned.contains('\t'));
    assert!(cleaned.starts_with("error: one two three"));
    assert!(cleaned.chars().count() <= 400);
}
