use crate::databases::files::{create, list};

#[test]
fn new_files_take_the_next_free_name_and_list_by_name() {
    let root = tempfile::tempdir().unwrap();
    assert!(list(root.path(), "app").unwrap().is_empty());
    let first = create(root.path(), "app").unwrap();
    let second = create(root.path(), "app").unwrap();
    assert!(first.ends_with("app/query.sql"));
    assert!(second.ends_with("app/query-2.sql"));
    std::fs::write(root.path().join("app/notes.txt"), "not sql").unwrap();
    // By name: `query-2.sql` sorts before `query.sql`.
    assert_eq!(list(root.path(), "app").unwrap(), [second, first]);
}

#[test]
fn rename_keeps_the_folder_and_refuses_odd_names_and_existing_files() {
    use crate::databases::{Error, files::rename};
    let root = tempfile::tempdir().unwrap();
    let first = create(root.path(), "app").unwrap();
    let second = create(root.path(), "app").unwrap();
    let renamed = rename(&first, " report ").unwrap();
    assert!(renamed.ends_with("app/report.sql"));
    assert!(!first.exists());
    for bad in ["", ".sql", "../up", "a/b", ".hidden", "tab\there"] {
        assert!(
            matches!(rename(&renamed, bad), Err(Error::Invalid { .. })),
            "{bad:?}"
        );
    }
    assert!(matches!(
        rename(&second, "report.sql"),
        Err(Error::FileExists(_))
    ));
    assert!(second.exists());
}

#[test]
fn duplicates_take_a_free_name_and_delete_removes() {
    use crate::databases::files::{duplicate, read, remove};
    let root = tempfile::tempdir().unwrap();
    let file = create(root.path(), "app").unwrap();
    std::fs::write(&file, "SELECT 1;").unwrap();
    let copy = duplicate(&file).unwrap();
    let again = duplicate(&file).unwrap();
    assert!(copy.ends_with("app/query-copy.sql"));
    assert!(again.ends_with("app/query-copy-2.sql"));
    assert_eq!(read(&copy).unwrap(), "SELECT 1;");
    remove(&copy).unwrap();
    assert!(!copy.exists());
}

/// On Linux a name differing only in case is another file, never replaced.
#[cfg(target_os = "linux")]
#[test]
fn a_case_variant_that_exists_is_not_replaced() {
    use crate::databases::{Error, files::rename};
    let root = tempfile::tempdir().unwrap();
    let file = create(root.path(), "app").unwrap();
    let other = root.path().join("app/Query.sql");
    std::fs::write(&other, "keep").unwrap();
    assert!(matches!(rename(&file, "Query"), Err(Error::FileExists(_))));
    assert_eq!(std::fs::read_to_string(&other).unwrap(), "keep");
}

#[test]
fn a_change_of_case_only_renames() {
    use crate::databases::files::rename;
    let root = tempfile::tempdir().unwrap();
    let file = create(root.path(), "app").unwrap();
    let renamed = rename(&file, "Query").unwrap();
    assert!(renamed.ends_with("app/Query.sql"));
    assert!(renamed.exists());
}
