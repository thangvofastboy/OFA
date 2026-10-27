use super::*;

#[test]
fn each_kind_comments_its_own_way() {
    assert_eq!(prefix("main.rs"), Some("//"));
    assert_eq!(prefix("app.PY"), Some("#"));
    assert_eq!(prefix("query.sql"), Some("--"));
    assert_eq!(prefix("Makefile"), Some("#"));
    assert_eq!(prefix("index.html"), None, "block comments only");
    assert_eq!(prefix(".bashrc"), None);
}

#[test]
fn each_kind_is_listed_once() {
    for table in [EXTENSIONS, NAMES] {
        let mut keys: Vec<&str> = table.iter().map(|(key, _)| *key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), table.len());
    }
}
