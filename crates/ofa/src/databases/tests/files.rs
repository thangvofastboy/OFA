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
