//! Replace in Files rewrites matches and nothing else.
use super::*;
use std::collections::HashSet;

fn regex(text: &str, is_regex: bool) -> Regex {
    Query {
        regex: is_regex,
        ..query(text)
    }
    .compile()
    .unwrap()
}

fn plain(text: &str) -> Replacement {
    Replacement {
        text: text.into(),
        expand: false,
    }
}

#[test]
fn replace_all_rewrites_every_match_and_leaves_busy_files_alone() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("a.php"), "$oldName = 1;\necho $OLDNAME;\n").unwrap();
    std::fs::write(dir.path().join("b.php"), "nothing here\n").unwrap();
    std::fs::write(dir.path().join("open.php"), "$oldName\n").unwrap();
    let files = ["a.php", "b.php", "open.php", "missing.php"];
    let busy = HashSet::from(["open.php".to_owned()]);
    let done = replace_all(
        dir.path(),
        &files,
        &regex("oldname", false),
        &plain("$newName"),
        &busy,
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(done.files, 1);
    assert_eq!(done.matches, 2);
    assert_eq!(done.skipped, ["open.php"]);
    let text = std::fs::read_to_string(dir.path().join("a.php")).unwrap();
    assert_eq!(
        text, "$$newName = 1;\necho $$newName;\n",
        "plain text is not expanded"
    );
    assert_eq!(
        std::fs::read_to_string(dir.path().join("open.php")).unwrap(),
        "$oldName\n"
    );
}

#[test]
fn regex_groups_expand_and_an_empty_match_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("a.rs"),
        "fn get_user() {}\nfn get_post() {}\n",
    )
    .unwrap();
    let grouped = Replacement {
        text: "fn fetch_$1()".into(),
        expand: true,
    };
    let done = replace_all(
        dir.path(),
        &["a.rs"],
        &regex(r"fn get_(\w+)\(\)", true),
        &grouped,
        &HashSet::new(),
        &AtomicBool::new(false),
    )
    .unwrap();
    assert_eq!(done.matches, 2);
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.rs")).unwrap(),
        "fn fetch_user() {}\nfn fetch_post() {}\n"
    );
    let empty = replace_all(
        dir.path(),
        &["a.rs"],
        &regex("x*", true),
        &plain("y"),
        &HashSet::new(),
        &AtomicBool::new(false),
    );
    assert!(matches!(empty, Err(Error::EmptyMatch)));
}

#[test]
fn one_line_is_replaced_and_a_moved_line_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("a.txt");
    std::fs::write(&path, "red\nred red\nblue\n").unwrap();
    let red = regex("red", false);
    assert_eq!(replace_line(&path, 2, &red, &plain("green")).unwrap(), 2);
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        "red\ngreen green\nblue\n"
    );
    assert!(matches!(
        replace_line(&path, 3, &red, &plain("x")),
        Err(Error::Moved)
    ));
    assert!(matches!(
        replace_line(&path, 9, &red, &plain("x")),
        Err(Error::Moved)
    ));
    assert_eq!(plain("green").preview(&red, "Red"), "green");
}
