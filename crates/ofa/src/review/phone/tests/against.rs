//! An agent task's changes: everything since the commit it started from,
//! committed and not.
use super::*;
use crate::review::diff::Revision;

/// Runs Git in `path`, which must succeed, and gives its output.
fn git(path: &str, args: &[&str]) -> String {
    let hooks = tempfile::tempdir().unwrap();
    let output = Command::new("git")
        .args(["-C", path])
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
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

#[test]
fn against_a_base_shows_committed_and_uncommitted_work_since_it() {
    let (_directory, input) = repository();
    let path = input.checkout.clone().unwrap();
    let base = git(&path, &["rev-parse", "HEAD"]);
    git(&path, &["add", "-A"]);
    git(&path, &["commit", "-qm", "the task's work"]);
    std::fs::write(std::path::Path::new(&path).join("later.rs"), "later\n").unwrap();

    let since = changes_in(&input, Scope::Against(Revision::parse(&base).unwrap())).unwrap();
    let mut paths: Vec<&str> = since.files.iter().map(|file| file.path.as_str()).collect();
    paths.sort_unstable();
    assert_eq!(paths, ["later.rs", "lib.rs", "new.rs"]);
    assert_eq!(since.branch, "main");
    let lib = since
        .files
        .iter()
        .find(|file| file.path == "lib.rs")
        .unwrap();
    assert!(lib.lines.as_ref().unwrap().contains(&Row {
        kind: "+",
        text: "two changed".into()
    }));

    // The phone's own view of the checkout still shows only what is not
    // committed.
    let uncommitted = changes(&input).unwrap();
    let paths: Vec<&str> = uncommitted
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect();
    assert_eq!(paths, ["later.rs"]);
}

#[test]
fn an_unknown_base_is_an_error() {
    let (_directory, input) = repository();
    let scope = Scope::Against(Revision::parse("nowhere").unwrap());
    assert!(changes_in(&input, scope).is_err());
}
