use super::*;

/// Only changed files list, under folders that start open; a folder the
/// user closes stays closed across a fresh listing, and revealing a file
/// opens it again.
#[test]
fn changed_only_lists_the_changes_with_folders_open() {
    let listing = listing(&[
        ("README.md", Some(Change::Modified)),
        ("src/main.rs", None),
        ("src/ui/view.rs", Some(Change::Added)),
        ("docs/guide.md", None),
    ]);
    let mut tree = Tree::new(&listing, HashSet::new(), true);
    assert_eq!(
        names(&tree),
        [
            (0, "src".to_owned()),
            (1, "ui".to_owned()),
            (2, "view.rs".to_owned()),
            (0, "README.md".to_owned()),
        ]
    );
    assert_eq!(tree.count, 2);

    tree.toggle("src");
    assert_eq!(
        names(&tree),
        [(0, "src".to_owned()), (0, "README.md".to_owned())]
    );
    let again = Tree::new(&listing, tree.flipped_folders(), true);
    assert_eq!(names(&again).len(), 2);

    tree.reveal("src/ui/view.rs");
    assert_eq!(names(&tree).len(), 4);
}
