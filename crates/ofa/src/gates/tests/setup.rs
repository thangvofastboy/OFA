use super::*;

#[test]
fn a_repository_is_ready_with_the_skill_and_the_package() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    assert!(!e2e_ready(root));
    std::fs::create_dir_all(root.join(".claude/skills/e2e")).unwrap();
    assert!(!e2e_ready(root));
    std::fs::write(
        root.join("package.json"),
        r#"{"devDependencies":{"e2e":"0.4.2"}}"#,
    )
    .unwrap();
    assert!(e2e_ready(root));
    assert!(crate::gates::setup::lists_e2e(
        br#"{"dependencies":{"e2e":"^0.4"}}"#
    ));
    assert!(!crate::gates::setup::lists_e2e(
        br#"{"dependencies":{"e2e-other":"1"}}"#
    ));
    assert!(!crate::gates::setup::lists_e2e(b"not json"));
}
