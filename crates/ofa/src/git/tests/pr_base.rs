//! A pull request is planned, base included, before anything is pushed.
use super::*;
use serde_json::json;

fn repository(id: &str, base: &str) -> serde_json::Value {
    json!({ "data": { "repository": { "id": id, "defaultBranchRef": { "name": base } } } })
}

#[test]
fn the_default_branch_is_refused_as_a_head() {
    assert!(matches!(
        pr_base(&repository("R_1", "main"), "main"),
        Err(Error::GitPullRequestBase)
    ));
}

#[test]
fn another_branch_gets_the_repository_and_its_base() {
    assert_eq!(
        pr_base(&repository("R_1", "main"), "feat/x").unwrap(),
        ("R_1".to_owned(), "main".to_owned())
    );
}

#[test]
fn a_repository_without_an_id_or_base_is_refused() {
    assert!(matches!(
        pr_base(&repository("", "main"), "feat/x"),
        Err(Error::PrRepository)
    ));
    assert!(matches!(
        pr_base(
            &json!({ "data": { "repository": { "id": "R_1" } } }),
            "feat/x"
        ),
        Err(Error::PrRepository)
    ));
}
