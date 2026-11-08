use super::super::cli::no_current_context;

#[test]
fn a_missing_current_context_is_told_apart_from_a_failure() {
    assert!(no_current_context("error: current-context is not set\n"));
    assert!(!no_current_context(
        "error: You must be logged in to the server (Unauthorized)\n"
    ));
}
