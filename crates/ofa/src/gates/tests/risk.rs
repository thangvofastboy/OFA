use crate::gates::risk::{risk, set_patterns};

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

#[cfg(any(target_os = "linux", target_os = "macos"))]
#[test]
fn a_risky_check_takes_a_checkpoint_the_dialog_lists() {
    use crate::checkpoint::{direct, local};
    use crate::gates::runner::checkpoint_before;
    let dir = crate::test_tempdir::private_tempdir().unwrap();
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args(["-c", "user.name=test", "-c", "user.email=test@example.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?} failed");
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(dir.path().join("a.txt"), "kept\n").unwrap();
    git(&["add", "a.txt"]);
    git(&["commit", "-q", "-m", "base"]);
    std::fs::write(dir.path().join("a.txt"), "edited\n").unwrap();

    let id = checkpoint_before(dir.path()).unwrap().unwrap();

    let checkout = local::checkout(dir.path()).unwrap();
    let listed = direct::list(&checkout, direct::here).unwrap();
    assert!(listed.iter().any(|checkpoint| checkpoint.id == id));
    // The working tree itself is untouched.
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.txt")).unwrap(),
        "edited\n"
    );
}
