use crate::argocd::cli::clean;

#[test]
fn a_complaint_is_one_bounded_line() {
    let said = format!("FATAL\n  not   logged in\t{}", "x".repeat(1_000));
    let cleaned = clean(&said);
    assert!(cleaned.starts_with("FATAL not logged in"));
    assert!(!cleaned.contains('\n') && !cleaned.contains('\t'));
    assert!(cleaned.chars().count() <= 400);
}
