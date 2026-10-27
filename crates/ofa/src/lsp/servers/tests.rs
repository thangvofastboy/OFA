#![allow(clippy::unwrap_used)]
use super::*;

#[test]
fn files_find_their_language_and_its_first_installed_server() {
    assert_eq!(language("main.rs").unwrap().id, "rust");
    assert_eq!(language("App.TSX").unwrap().id, "typescriptreact");
    assert!(language("notes.md").is_none());
    assert!(language(".rs").is_none());
    let python = language("app.py").unwrap();
    let only_pylsp = |command: &str| command == "pylsp";
    assert_eq!(pick(python, only_pylsp).unwrap().command, "pylsp");
    assert_eq!(
        pick(python, |_| true).unwrap().command,
        "pyright-langserver"
    );
    assert!(pick(python, |_| false).is_none());
}

#[test]
fn each_extension_is_listed_once() {
    let mut keys: Vec<&str> = EXTENSIONS.iter().map(|(key, _, _)| *key).collect();
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), EXTENSIONS.len());
}

#[test]
fn the_root_is_the_checkout_holding_the_file() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(".git")).unwrap();
    std::fs::create_dir_all(dir.path().join("src/deep")).unwrap();
    let file = dir.path().join("src/deep/main.rs");
    assert_eq!(root(&file).unwrap(), dir.path());
    let loose = tempfile::tempdir().unwrap();
    let alone = loose.path().join("a.py");
    // Outside any checkout, the file's folder, unless the temp folder
    // itself lies in one.
    let found = root(&alone).unwrap();
    assert!(alone.starts_with(&found));
}
