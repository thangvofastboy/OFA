#![allow(clippy::unwrap_used)]
// Not a glob: the parent's `gpui::*` would shadow `#[test]`.
use super::{find, targets};

#[test]
fn a_projects_files_name_its_tasks() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    std::fs::write(
        root.join("package.json"),
        r#"{"scripts": {"build": "x", "test:unit": "y", "bad; rm -rf /": "z"}}"#,
    )
    .unwrap();
    std::fs::write(root.join("pnpm-lock.yaml"), "").unwrap();
    std::fs::write(root.join("composer.json"), r#"{"scripts": {"lint": "x"}}"#).unwrap();
    std::fs::write(
        root.join("Makefile"),
        "all: build\n\tcc\n.PHONY: all\nVAR := 1\n%.o: %.c\nclean:\n",
    )
    .unwrap();
    let lines: Vec<String> = find(root).into_iter().map(|task| task.line).collect();
    assert_eq!(
        lines,
        [
            "pnpm run build",
            "pnpm run test:unit",
            "composer run-script lint",
            "make all",
            "make clean",
        ]
    );
}

#[test]
fn makefile_and_justfile_targets_skip_assignments() {
    assert_eq!(
        targets("a:\nb c: a\nx := 1\n\trecipe:\n# c:\na:\n"),
        ["a", "b"]
    );
}
