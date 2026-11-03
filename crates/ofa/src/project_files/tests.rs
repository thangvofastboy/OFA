#![allow(clippy::unwrap_used)]

use super::*;

#[test]
fn porcelain_marks_each_kind_of_change() {
    let text = " M src/a.rs\0A  src/new.rs\0 D gone.txt\0?? notes/todo.md\0UU merge.rs\0";
    let parsed = parse_status(text);
    assert_eq!(
        parsed,
        [
            ("src/a.rs".to_owned(), Change::Modified),
            ("src/new.rs".to_owned(), Change::Added),
            ("gone.txt".to_owned(), Change::Deleted),
            ("notes/todo.md".to_owned(), Change::Untracked),
            ("merge.rs".to_owned(), Change::Conflicted),
        ]
    );
}

#[test]
fn a_rename_keeps_only_the_new_path() {
    // `R  new` is followed by its old path as a separate field.
    let parsed = parse_status("R  new/name.rs\0old/name.rs\0 M other.rs\0");
    assert_eq!(
        parsed,
        [
            ("new/name.rs".to_owned(), Change::Renamed),
            ("other.rs".to_owned(), Change::Modified),
        ]
    );
}

#[test]
fn malformed_and_empty_entries_are_skipped() {
    assert!(parse_status("").is_empty());
    assert!(parse_status("M\0 M\0").is_empty());
    assert_eq!(Change::Modified.mark(), "M");
    assert_eq!(Change::Untracked.mark(), "?");
}

fn repo() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir.path())
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "git {args:?} failed");
    };
    git(&["init", "-q"]);
    std::fs::write(dir.path().join("Kept.txt"), "kept").unwrap();
    std::fs::write(dir.path().join("Gone.txt"), "gone").unwrap();
    git(&["add", "."]);
    git(&["commit", "-q", "-m", "base"]);
    dir
}

#[test]
fn read_marks_files_in_a_new_directory_and_a_deleted_file_and_lowercases_paths() {
    let dir = repo();
    std::fs::remove_file(dir.path().join("Gone.txt")).unwrap();
    std::fs::create_dir_all(dir.path().join("fresh/deep")).unwrap();
    std::fs::write(dir.path().join("fresh/deep/New.rs"), "x").unwrap();

    let listing = read(dir.path().to_str().unwrap()).unwrap();
    let by_path = |path: &str| {
        listing
            .files
            .iter()
            .find(|entry| entry.path == path)
            .unwrap()
    };

    // Each file of an untracked directory is marked, not a folded `fresh/`.
    assert_eq!(by_path("fresh/deep/New.rs").change, Some(Change::Untracked));
    assert_eq!(by_path("Gone.txt").change, Some(Change::Deleted));
    assert_eq!(by_path("Kept.txt").change, None);
    assert_eq!(by_path("Kept.txt").lower, "kept.txt");
    assert_eq!(listing.changed, 2);
}

#[test]
fn a_cut_keeps_every_change_and_fills_the_rest_in_order() {
    let paths: Vec<&str> = vec!["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];
    let changed = |path: &str| matches!(path, "h" | "i" | "j");
    let kept = cut(paths, changed, 5);
    assert_eq!(kept, ["a", "b", "h", "i", "j"]);
}

#[test]
fn a_cut_never_exceeds_its_limit_even_when_only_changes_remain() {
    let paths: Vec<&str> = vec!["a", "b", "c", "d"];
    assert_eq!(cut(paths.clone(), |_| true, 3), ["a", "b", "c"]);
    assert_eq!(cut(paths.clone(), |_| false, 2), ["a", "b"]);
    assert_eq!(cut(paths, |_| false, 10).len(), 4);
}

#[test]
fn numstat_counts_each_file_and_follows_a_rename() {
    let text = [
        "3\t1\tsrc/a.rs",
        "-\t-\tlogo.png",
        "2\t0\t",
        "old.rs",
        "new.rs",
        "",
    ]
    .join("\0");
    let counted = parse_numstat(&text);
    assert_eq!(counted.get("src/a.rs"), Some(&(3, 1)));
    assert_eq!(counted.get("new.rs"), Some(&(2, 0)));
    assert!(!counted.contains_key("logo.png"));
    assert!(!counted.contains_key("old.rs"));
    assert!(parse_numstat("").is_empty());
}
