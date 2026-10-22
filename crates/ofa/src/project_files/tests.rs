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
