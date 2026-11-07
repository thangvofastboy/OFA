use crate::databases::history::{MAX_ENTRIES, load, push};

#[test]
fn a_repeated_query_moves_to_the_newest_end() {
    let root = tempfile::tempdir().unwrap();
    push(root.path(), "app", "select 1;").unwrap();
    push(root.path(), "app", "select 2;").unwrap();
    let list = push(root.path(), "app", "select 1;").unwrap();
    assert_eq!(list, ["select 2;", "select 1;"]);
    assert_eq!(load(root.path(), "app").unwrap(), list);
}

#[test]
fn history_keeps_only_the_newest_entries_and_skips_bad_lines() {
    let root = tempfile::tempdir().unwrap();
    for n in 0..MAX_ENTRIES + 5 {
        push(root.path(), "app", &format!("select {n};")).unwrap();
    }
    let list = load(root.path(), "app").unwrap();
    assert_eq!(list.len(), MAX_ENTRIES);
    assert_eq!(list.first().map(String::as_str), Some("select 5;"));
    let file = root.path().join("app/history.jsonl");
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str("not json\n");
    std::fs::write(&file, text).unwrap();
    assert_eq!(load(root.path(), "app").unwrap(), list);
}

#[test]
fn a_query_with_quotes_and_lines_round_trips() {
    let root = tempfile::tempdir().unwrap();
    let sql = "select 'a\"b',\n  \"c\" from t;";
    push(root.path(), "app", sql).unwrap();
    assert_eq!(load(root.path(), "app").unwrap(), [sql]);
}

#[test]
fn a_query_with_a_password_or_too_long_runs_but_is_not_kept() {
    use crate::databases::history::{MAX_ENTRY_BYTES, keeps};
    for secret in [
        "ALTER USER app WITH PASSWORD 'hunter2';",
        "CREATE USER 'a'@'%' IDENTIFIED BY 'x';",
        "AUTH default hunter2",
        "config set requirepass hunter2",
    ] {
        assert!(!keeps(secret), "{secret}");
    }
    assert!(!keeps(&"x".repeat(MAX_ENTRY_BYTES + 1)));
    assert!(keeps("SELECT * FROM users WHERE author = 'x';"));
    let root = tempfile::tempdir().unwrap();
    push(root.path(), "app", "select 1;").unwrap();
    let list = push(root.path(), "app", "AUTH hunter2").unwrap();
    assert_eq!(list, ["select 1;"]);
    let text = std::fs::read_to_string(root.path().join("app/history.jsonl")).unwrap();
    assert!(!text.contains("hunter2"));
}

#[cfg(unix)]
#[test]
fn the_history_file_is_private_to_its_owner() {
    use std::os::unix::fs::PermissionsExt;
    let root = tempfile::tempdir().unwrap();
    push(root.path(), "app", "select 1;").unwrap();
    let mode = std::fs::metadata(root.path().join("app/history.jsonl"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}
