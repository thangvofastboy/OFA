#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn built_in_risky_commands_are_named() {
    assert!(risk("rm -rf target/debug").unwrap().contains("rm -rf"));
    assert!(risk("git reset --hard HEAD~1").is_some());
    assert!(risk("git push --force origin main").is_some());
    assert!(risk("git push -f origin main").is_some());
    assert!(risk("RM -RF build").is_some());
    assert!(risk("cargo test --all").is_none());
    assert!(risk("git push origin main").is_none());
}

#[test]
fn configured_patterns_match_case_insensitively_and_blank_ones_are_dropped() {
    set_patterns(&["Terraform Destroy".into(), "  ".into()]);
    assert!(risk("terraform destroy -auto-approve").is_some());
    assert!(risk("TERRAFORM DESTROY").is_some());
    assert!(risk("terraform plan").is_none());
    set_patterns(&[]);
    assert!(risk("terraform destroy").is_none());
}

#[test]
fn a_restore_point_names_the_state_of_a_dirty_checkout() -> crate::Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?} failed");
        String::from_utf8(output.stdout).unwrap()
    };
    git(&["init", "-q"]);
    std::fs::write(dir.path().join("a.txt"), "kept\n").unwrap();
    git(&["add", "a.txt"]);
    git(&["commit", "-q", "-m", "base"]);
    std::fs::write(dir.path().join("a.txt"), "edited\n").unwrap();

    let name = snapshot(dir.path(), &|| false)?;

    assert!(name.starts_with("refs/ofa/restore/"));
    let saved = git(&["show", &format!("{name}:a.txt")]);
    assert_eq!(saved, "edited\n");
    // The working tree itself is untouched.
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.txt")).unwrap(),
        "edited\n"
    );
    Ok(())
}
