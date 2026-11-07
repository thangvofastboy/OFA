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
