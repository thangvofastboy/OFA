#![allow(clippy::unwrap_used)]
use super::*;
use std::path::PathBuf;

#[test]
fn launch_json_comments_and_trailing_commas_are_read() {
    let text = r#"{
        // VS Code writes comments
        "configurations": [
            {"type": "node", "request": "launch", "name": "Node"},
            {"type": "python", "request": "launch", "name": "App", "program": "${workspaceFolder}/app.py", /* here */ "args": ["${fileBasenameNoExtension}",],},
        ],
    }"#;
    let root = PathBuf::from("/work");
    let file = PathBuf::from("/work/src/main.py");
    let launch = from_file(text, &root, &file).unwrap().unwrap();
    assert_eq!(launch.adapter.command, "python3");
    assert_eq!(launch.name, "App");
    assert_eq!(launch.arguments["program"], "/work/app.py");
    assert_eq!(launch.arguments["args"][0], "main");
    assert_eq!(
        strip_jsonc(r#"{"url": "http://x//y", "a": [1,],}"#),
        r#"{"url": "http://x//y", "a": [1]}"#
    );
}

#[test]
fn a_file_without_a_launch_json_is_debugged_by_its_kind() {
    let root = PathBuf::from("/work/app");
    let python = for_file(&root, &root.join("main.py")).unwrap();
    assert_eq!(python.arguments["program"], "/work/app/main.py");
    let rust = for_file(&root, &root.join("src/main.rs")).unwrap();
    assert_eq!(rust.adapter.command, "lldb-dap");
    assert_eq!(rust.arguments["program"], "/work/app/target/debug/app");
    assert!(matches!(
        for_file(&root, &root.join("notes.txt")),
        Err(Error::NoAdapter(_))
    ));
}
