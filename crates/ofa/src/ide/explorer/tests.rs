use super::*;
use crate::project_files::Entry;

mod changed_only;

fn listing(files: &[(&str, Option<Change>)]) -> Listing {
    Listing {
        files: files
            .iter()
            .map(|(path, change)| Entry {
                path: (*path).to_owned(),
                lower: path.to_lowercase(),
                change: *change,
                lines: None,
            })
            .collect(),
        truncated: false,
        changed: files.iter().filter(|(_, change)| change.is_some()).count(),
        staged: Default::default(),
    }
}

fn names(tree: &Tree) -> Vec<(usize, String)> {
    tree.rows()
        .iter()
        .map(|row| (row.depth, row.name.clone()))
        .collect()
}

#[test]
fn folders_come_first_and_open_one_level_at_a_time() {
    let listing = listing(&[
        ("README.md", None),
        ("src/main.rs", None),
        ("src/ui/view.rs", Some(Change::Modified)),
        ("Cargo.toml", None),
    ]);
    let mut tree = Tree::new(&listing, HashSet::new(), false);
    assert_eq!(
        names(&tree),
        [
            (0, "src".to_owned()),
            (0, "Cargo.toml".to_owned()),
            (0, "README.md".to_owned())
        ]
    );
    tree.toggle("src");
    assert_eq!(
        names(&tree),
        [
            (0, "src".to_owned()),
            (1, "ui".to_owned()),
            (1, "main.rs".to_owned()),
            (0, "Cargo.toml".to_owned()),
            (0, "README.md".to_owned())
        ]
    );
    tree.toggle("src");
    assert_eq!(tree.rows().len(), 3);
}

#[test]
fn a_folder_holding_a_change_is_marked() {
    let listing = listing(&[
        ("src/ui/view.rs", Some(Change::Modified)),
        ("docs/guide.md", None),
    ]);
    let tree = Tree::new(&listing, HashSet::from(["src".to_owned()]), false);
    let rows = tree.rows();
    let kind = |name: &str| rows.iter().find(|row| row.name == name).map(|row| row.kind);
    assert_eq!(
        kind("src"),
        Some(RowKind::Folder {
            open: true,
            changed: true
        })
    );
    assert_eq!(
        kind("ui"),
        Some(RowKind::Folder {
            open: false,
            changed: true
        })
    );
    assert_eq!(
        kind("docs"),
        Some(RowKind::Folder {
            open: false,
            changed: false
        })
    );
}

#[test]
fn revealing_a_file_opens_the_folders_above_it() {
    let listing = listing(&[("a/b/c.rs", None)]);
    let mut tree = Tree::new(&listing, HashSet::new(), false);
    tree.reveal("a/b/c.rs");
    let rows = tree.rows();
    assert_eq!(rows.last().map(|row| row.path.as_str()), Some("a/b/c.rs"));
    assert_eq!(rows.last().map(|row| row.depth), Some(2));
    // Open folders survive a fresh listing.
    let again = Tree::new(&listing, tree.flipped_folders(), false);
    assert_eq!(again.rows().len(), 3);
}
