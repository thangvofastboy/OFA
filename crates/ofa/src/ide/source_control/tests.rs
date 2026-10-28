#![allow(clippy::unwrap_used)]
// Not a glob: the parent's `gpui::*` would shadow `#[test]`.
use super::{Error, Op, run};
use std::path::Path;
use std::process::Command;

fn repository() -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .arg("-C")
            .arg(directory.path())
            .args(["-c", "user.name=Ann", "-c", "user.email=a@example.invalid"])
            .args([
                "-c",
                "commit.gpgsign=false",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
    };
    git(&["init", "-q"]);
    git(&["config", "user.name", "Ann"]);
    git(&["config", "user.email", "a@example.invalid"]);
    git(&["config", "commit.gpgsign", "false"]);
    std::fs::write(directory.path().join("a.txt"), "a\n").unwrap();
    std::fs::write(directory.path().join("b.txt"), "b\n").unwrap();
    directory
}

fn staged(root: &Path) -> std::collections::HashSet<String> {
    crate::project_files::read(root.to_str().unwrap())
        .unwrap()
        .staged
}

#[test]
fn files_stage_unstage_and_commit() {
    let directory = repository();
    let root = directory.path();
    run(root, &Op::Stage("a.txt".into())).unwrap();
    assert_eq!(staged(root), ["a.txt".to_owned()].into());
    run(root, &Op::Unstage("a.txt".into())).unwrap();
    assert!(staged(root).is_empty());
    run(root, &Op::Stage("a.txt".into())).unwrap();
    let said = run(
        root,
        &Op::Commit {
            message: "first".into(),
            all: false,
        },
    )
    .unwrap();
    assert!(said.contains("first"), "{said}");
    // Only the staged file was committed; the other is still new.
    let listing = crate::project_files::read(root.to_str().unwrap()).unwrap();
    let changed: Vec<&str> = listing
        .files
        .iter()
        .filter(|file| file.change.is_some())
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(changed, ["b.txt"]);
    assert!(matches!(
        run(
            root,
            &Op::Commit {
                message: "  ".into(),
                all: true
            }
        ),
        Err(crate::Error::IdeCommit(Error::NoMessage))
    ));
}

#[test]
fn the_index_column_names_staged_files() {
    let status = "M  one\0 M two\0?? three\0R  new\0old\0A  four\0";
    let found = crate::project_files::parse_staged(status);
    let mut found: Vec<&str> = found.iter().map(String::as_str).collect();
    found.sort_unstable();
    assert_eq!(found, ["four", "new", "one"]);
}
