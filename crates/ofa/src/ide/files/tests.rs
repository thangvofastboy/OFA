#![allow(clippy::unwrap_used)]
use super::*;

#[test]
fn files_and_folders_are_made_inside_the_project_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let made = apply(
        root,
        &Change::Create {
            path: "src/new.rs".into(),
            folder: false,
        },
    )
    .unwrap();
    assert_eq!(made.as_deref(), Some("src/new.rs"));
    assert!(root.join("src/new.rs").is_file(), "its folder is made too");
    apply(
        root,
        &Change::Create {
            path: "docs/".into(),
            folder: true,
        },
    )
    .unwrap();
    assert!(root.join("docs").is_dir());
    assert!(matches!(
        apply(
            root,
            &Change::Create {
                path: "src/new.rs".into(),
                folder: false
            }
        ),
        Err(Error::Exists(_))
    ));
    for bad in ["", "../out.rs", "/etc/x", "a/../../b", "."] {
        assert!(
            matches!(
                apply(
                    root,
                    &Change::Create {
                        path: bad.into(),
                        folder: false
                    }
                ),
                Err(Error::InvalidName)
            ),
            "{bad:?}"
        );
    }
}

#[test]
fn renaming_keeps_what_exists_and_deleting_removes_folders_whole() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("a")).unwrap();
    std::fs::write(root.join("a/one.rs"), "1").unwrap();
    std::fs::write(root.join("two.rs"), "2").unwrap();
    let rename = |from: &str, to: &str| Change::Rename {
        from: from.into(),
        to: to.into(),
    };
    assert!(matches!(
        apply(root, &rename("two.rs", "a/one.rs")),
        Err(Error::Exists(_))
    ));
    assert_eq!(std::fs::read_to_string(root.join("a/one.rs")).unwrap(), "1");
    apply(root, &rename("two.rs", "b/two.rs")).unwrap();
    assert_eq!(std::fs::read_to_string(root.join("b/two.rs")).unwrap(), "2");
    apply(root, &Change::Delete { path: "a".into() }).unwrap();
    assert!(!root.join("a").exists());
    assert!(matches!(
        apply(root, &Change::Delete { path: "a".into() }),
        Err(Error::Io {
            action: "delete",
            ..
        })
    ));
}

// Only the refusals: a real trash would leave test files in the user's own.
#[test]
fn trashing_stays_inside_the_project_and_reports_what_failed() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for path in ["../outside", "/etc/hosts", ""] {
        let change = Change::Trash { path: path.into() };
        assert!(
            matches!(apply(root, &change), Err(Error::InvalidName)),
            "{path}"
        );
    }
    let missing = Change::Trash {
        path: "missing.rs".into(),
    };
    match apply(root, &missing) {
        Err(Error::Trash { path, .. }) => assert_eq!(path, root.join("missing.rs")),
        other => panic!("{other:?}"),
    }
}

/// A name through a linked folder is refused, so nothing is made, renamed,
/// trashed or deleted outside the checkout; a missing rename source leaves
/// no folders.
#[cfg(unix)]
#[test]
fn linked_folders_are_not_gone_through() {
    let root = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("keep.txt"), "keep").unwrap();
    std::os::unix::fs::symlink(outside.path(), root.path().join("link")).unwrap();
    for change in [
        Change::Create {
            path: "link/new.txt".into(),
            folder: false,
        },
        Change::Trash {
            path: "link/keep.txt".into(),
        },
        Change::Delete {
            path: "link/keep.txt".into(),
        },
        Change::Rename {
            from: "link/keep.txt".into(),
            to: "kept.txt".into(),
        },
    ] {
        assert!(
            matches!(apply(root.path(), &change), Err(Error::Linked(_))),
            "{change:?}"
        );
    }
    assert!(outside.path().join("keep.txt").exists());
    assert!(!outside.path().join("new.txt").exists());
    let missing = Change::Rename {
        from: "gone.txt".into(),
        to: "made/here.txt".into(),
    };
    assert!(apply(root.path(), &missing).is_err());
    assert!(!root.path().join("made").exists());
    // Deleting the link itself removes the link, not its target.
    apply(
        root.path(),
        &Change::Delete {
            path: "link".into(),
        },
    )
    .unwrap();
    assert!(outside.path().join("keep.txt").exists());
}
