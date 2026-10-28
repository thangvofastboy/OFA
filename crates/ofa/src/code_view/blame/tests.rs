#![allow(clippy::unwrap_used)]
use super::*;
use std::process::Command;

const A: &str = "1111111111111111111111111111111111111111";
const B: &str = "2222222222222222222222222222222222222222";

/// A repository whose `lib.rs` has a line from each of two commits, then
/// an uncommitted one. Returns its directory.
pub(crate) fn repository() -> tempfile::TempDir {
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().to_str().unwrap().to_owned();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args([
                "-C",
                &path,
                "-c",
                "user.name=Ann",
                "-c",
                "user.email=a@example.invalid",
            ])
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
    let file = directory.path().join("lib.rs");
    git(&["init", "-q"]);
    std::fs::write(&file, "one\n").unwrap();
    git(&["add", "-A"]);
    git(&["commit", "-qm", "first"]);
    std::fs::write(&file, "one\ntwo\n").unwrap();
    git(&["commit", "-qam", "second"]);
    std::fs::write(&file, "one\ntwo\nthree\n").unwrap();
    directory
}

#[test]
fn porcelain_names_each_lines_commit_once() {
    let text = format!(
        "{A} 1 1 2\nauthor Ann\nauthor-time 100\nsummary fix \u{202e}it\nfilename lib.rs\n\tone\n\
         {A} 2 2\n\ttwo\n\
         {B} 3 3 1\nauthor Bob\nauthor-time 200\nsummary more\nprevious {A} lib.rs\nfilename lib.rs\n\tthree\n\
         {UNCOMMITTED} 4 4 1\nauthor Not Committed Yet\nauthor-time 300\nsummary Version of lib.rs from lib.rs\nfilename lib.rs\n\t{A} looks like a hash\n"
    );
    let blame = parse(&text);
    assert_eq!(blame.len(), 4);
    let first = blame.line(0).unwrap();
    assert_eq!((first.author.as_str(), first.time), ("Ann", 100));
    assert_eq!(first.summary, "fix it");
    assert_eq!(first.short(), "1111111");
    assert_eq!(blame.line(1), blame.line(0));
    assert_eq!(blame.line(2).unwrap().author, "Bob");
    assert!(blame.line(3).unwrap().uncommitted());
    assert!(blame.line(4).is_none());
    let runs: Vec<bool> = (0..4).map(|row| blame.starts_run(row)).collect();
    assert_eq!(runs, [true, false, true, true]);
}

#[test]
fn a_file_on_disk_is_blamed_with_its_working_tree_lines() {
    let directory = repository();
    let blame = read(&directory.path().join("lib.rs")).unwrap();
    assert_eq!(blame.len(), 3);
    let summaries: Vec<&str> = (0..3)
        .map(|row| blame.line(row).unwrap().summary.as_str())
        .collect();
    assert_eq!(&summaries[..2], ["first", "second"]);
    assert!(blame.line(2).unwrap().uncommitted());
    assert_eq!(blame.line(0).unwrap().author, "Ann");

    std::fs::write(directory.path().join("loose.rs"), "x\n").unwrap();
    assert!(read(&directory.path().join("loose.rs")).is_err());
}
