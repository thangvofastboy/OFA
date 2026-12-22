#![allow(clippy::unwrap_used)]
use super::*;
use std::process::Command;

/// A repository with one edited file and one untracked file.
fn repository() -> (tempfile::TempDir, Input) {
    let directory = tempfile::tempdir().unwrap();
    let hooks = tempfile::tempdir().unwrap();
    let path = directory.path().canonicalize().unwrap();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .arg("-C")
            .arg(&path)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(["-c", "commit.gpgsign=false", "-c"])
            .arg(format!("core.hooksPath={}", hooks.path().display()))
            .args(args)
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
    };
    git(&["init", "-q", "-b", "main"]);
    std::fs::write(path.join("lib.rs"), "one\ntwo\n").unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "base"]);
    std::fs::write(path.join("lib.rs"), "one\ntwo changed\n").unwrap();
    std::fs::write(path.join("new.rs"), "fresh\n").unwrap();
    let input = Input {
        checkout: Some(path.to_str().unwrap().to_owned()),
        repo_key: Some(path.join(".git").to_str().unwrap().to_owned()),
        branch: "main".into(),
    };
    (directory, input)
}

#[test]
fn lists_each_changed_file_with_its_lines() {
    let (_directory, input) = repository();
    let changes = changes(&input).unwrap();
    assert_eq!(changes.branch, "main");
    assert_eq!(changes.more, 0);
    let lib = changes
        .files
        .iter()
        .find(|file| file.path == "lib.rs")
        .unwrap();
    assert_eq!(
        (lib.status, lib.added, lib.removed),
        ("M", Some(1), Some(1))
    );
    let lines = lib.lines.as_ref().unwrap();
    assert!(lines.contains(&Row {
        kind: "-",
        text: "two".into()
    }));
    assert!(lines.contains(&Row {
        kind: "+",
        text: "two changed".into()
    }));
    let new = changes
        .files
        .iter()
        .find(|file| file.path == "new.rs")
        .unwrap();
    assert_eq!(new.status, "A");
    assert!(new.lines.as_ref().unwrap().contains(&Row {
        kind: "+",
        text: "fresh".into()
    }));
}

#[test]
fn lines_stop_at_the_budget_and_long_lines_are_cut() {
    let long = "x".repeat(MAX_CHARS + 50);
    let file = diff::Lines::added(&format!("{long}\nb\n"));
    let mut left = MAX_LINES;
    let rows = rows(&file, &mut left).unwrap();
    assert_eq!(rows[1].text.chars().count(), MAX_CHARS);
    assert_eq!(left, MAX_LINES - file.len());
    let mut spent = 1;
    assert!(super::rows(&file, &mut spent).is_none());
    assert_eq!(spent, 1);
}

mod against;
