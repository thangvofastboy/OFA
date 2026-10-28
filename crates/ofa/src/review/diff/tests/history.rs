//! Comparing with a picked revision and showing one commit, against a real
//! repository, and the history and refs the pickers list.
use super::*;
use crate::review::diff::history::{self, RefKind, Revision};
use std::process::Command;

/// A repository on `feature`: `base` on `trunk` (tagged `v1`), then one
/// commit editing `lib.rs`, then an uncommitted edit and an untracked file.
fn repository() -> (tempfile::TempDir, Input) {
    let directory = tempfile::tempdir().unwrap();
    let hooks = tempfile::tempdir().unwrap();
    let path = directory.path().to_str().unwrap().to_owned();
    let git = |args: &[&str]| {
        let output = Command::new("git")
            .args(["-C", &path, "-c", "user.name=Test"])
            .args(["-c", "user.email=test@example.invalid"])
            .args(["-c", "commit.gpgsign=false", "-c", "tag.gpgsign=false"])
            .arg("-c")
            .arg(format!("core.hooksPath={}", hooks.path().display()))
            .args(args)
            .env_remove("GIT_DIR")
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?}: {output:?}");
    };
    let write = |name: &str, text: &str| std::fs::write(directory.path().join(name), text).unwrap();
    git(&["init", "-q", "-b", "trunk"]);
    write("lib.rs", "one\ntwo\nthree\n");
    write("notes.md", "notes\n");
    git(&["add", "-A"]);
    git(&["commit", "-qm", "base"]);
    git(&["tag", "v1"]);
    git(&["switch", "-qc", "feature"]);
    write("lib.rs", "one\ntwo changed\nthree\n");
    git(&["commit", "-qam", "change two"]);
    write("notes.md", "notes\nmore\n");
    write("new.rs", "fresh\n");
    let checkout = directory.path().canonicalize().unwrap();
    let input = Input {
        checkout: Some(checkout.to_str().unwrap().to_owned()),
        repo_key: Some(checkout.join(".git").to_str().unwrap().to_owned()),
        branch: "feature".into(),
    };
    (directory, input)
}

fn paths(loaded: &Loaded) -> Vec<&str> {
    loaded
        .diff
        .files
        .iter()
        .map(|file| file.path.as_str())
        .collect()
}

#[test]
fn revisions_refuse_options_ranges_and_pathspecs() {
    for good in [
        "main",
        "origin/main",
        "v1.2",
        "HEAD~3",
        "abc1234",
        "feature^",
    ] {
        assert_eq!(Revision::parse(good).unwrap().to_string(), good);
    }
    assert_eq!(Revision::parse("  main ").unwrap().to_string(), "main");
    for bad in [
        "",
        "-p",
        "--all",
        "a..b",
        "a...b",
        "HEAD:lib.rs",
        ":/fix",
        "a b",
        "*",
        "/x",
        ".hidden",
        "a\nb",
    ] {
        assert!(matches!(
            Revision::parse(bad),
            Err(history::Error::Invalid(_))
        ));
    }
}

#[test]
fn comparing_with_a_revision_includes_uncommitted_work() {
    let (_directory, input) = repository();
    let against = Scope::Against(Revision::parse("v1").unwrap());
    let loaded = load(&input, against, None, false).unwrap();
    assert_eq!(paths(&loaded), ["lib.rs", "new.rs", "notes.md"]);
    assert_eq!(loaded.base.as_deref(), Some("v1"));
    assert!(loaded.diff.before.starts_with("v1 at "));

    let unknown = Scope::Against(Revision::parse("nowhere").unwrap());
    assert!(matches!(
        load(&input, unknown, None, false),
        Err(crate::Error::GitHistory(history::Error::Unknown(_)))
    ));
}

#[test]
fn a_commit_shows_only_its_own_changes() {
    let (_directory, input) = repository();
    let mut loaded = load(
        &input,
        Scope::Commit(Revision::parse("HEAD").unwrap()),
        None,
        false,
    )
    .unwrap();
    loaded.read_all();
    assert_eq!(paths(&loaded), ["lib.rs"]);
    let lines = loaded.diff.files[0].lines().unwrap();
    let added: Vec<&str> = lines
        .iter()
        .filter(|line| line.kind == Kind::Added)
        .map(|line| lines.text_of(line))
        .collect();
    assert_eq!(added, ["two changed"]);
    // A note on it names the commit its number counts in.
    let at = (0..lines.len())
        .find(|&line| lines.text(line) == "two changed")
        .unwrap();
    let Some(Anchor::Line { before, .. }) = loaded.diff.anchor(RowId::Line { file: 0, line: at })
    else {
        panic!("no line anchor");
    };
    assert!(before.unwrap().starts_with("commit "));
    assert!(!Scope::Commit(Revision::parse("HEAD").unwrap()).ends_at_working_tree());

    // The root commit is compared with an empty tree.
    let root = load(
        &input,
        Scope::Commit(Revision::parse("v1").unwrap()),
        None,
        false,
    )
    .unwrap();
    assert_eq!(paths(&root), ["lib.rs", "notes.md"]);
    assert_eq!(root.diff.before, "an empty tree");
}

#[test]
fn history_and_refs_list_newest_first() {
    let (directory, _input) = repository();
    let checkout = directory.path().to_str().unwrap();
    let all = history::log(checkout, None).unwrap();
    let subjects: Vec<&str> = all.iter().map(|commit| commit.subject.as_str()).collect();
    assert_eq!(subjects, ["change two", "base"]);
    assert_eq!(all[0].author, "Test");
    assert_eq!(all[0].hash.len(), 40);

    let notes = history::log(checkout, Some("notes.md")).unwrap();
    assert_eq!(notes.len(), 1);
    assert_eq!(notes[0].subject, "base");

    let refs = history::refs(checkout).unwrap();
    let named = |name: &str| {
        refs.iter()
            .find(|found| found.name == name)
            .map(|found| found.kind)
    };
    assert_eq!(named("feature"), Some(RefKind::Branch));
    assert_eq!(named("trunk"), Some(RefKind::Branch));
    assert_eq!(named("v1"), Some(RefKind::Tag));
}

#[test]
fn listings_parse_and_drop_unsafe_text() {
    let log = "a\u{1f}a1\u{1f}Ann\u{1f}100\u{1f}fix \u{202e}it\u{1f}more\nbroken line\n";
    let commits = history::parse_log(log);
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].subject, "fix it\u{1f}more".replace('\u{1f}', ""));
    assert_eq!(commits[0].time, 100);

    let refs = history::parse_refs(
        "refs/remotes/origin/HEAD\u{1f}origin\u{1f}abc\u{1f}x\n\
         refs/remotes/origin/main\u{1f}origin/main\u{1f}abc\u{1f}x\n\
         refs/tags/v2\u{1f}v2\u{1f}def\u{1f}y\n",
    );
    let kinds: Vec<(&str, RefKind)> = refs
        .iter()
        .map(|found| (found.name.as_str(), found.kind))
        .collect();
    assert_eq!(
        kinds,
        [("origin/main", RefKind::Remote), ("v2", RefKind::Tag)]
    );
}
