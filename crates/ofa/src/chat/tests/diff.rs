use crate::chat::diff::{LineKind, MAX_DIFF_LINES, from_tool};
use serde_json::json;

#[test]
fn parses_edit_multi_edit_and_write_and_strips_unsafe_chars() {
    let edit = from_tool(
        "Edit",
        &json!({
            "file_path": "src/main.rs",
            "old_string": "ctx\nold line\nend",
            "new_string": "ctx\nnew\u{202E} line\nend"
        }),
    )
    .unwrap();
    assert_eq!(edit.added, 1);
    assert_eq!(edit.removed, 1);
    assert_eq!(edit.lines[0].kind, LineKind::Removed);
    assert_eq!(edit.lines[0].text, "old line");
    assert_eq!(edit.lines[1].kind, LineKind::Added);
    assert_eq!(edit.lines[1].text, "new line");
    assert!(!edit.truncated);

    let multi = from_tool(
        "MultiEdit",
        &json!({
            "file_path": "src/lib.rs",
            "edits": [
                { "old_string": "a", "new_string": "b" },
                { "old_string": "c", "new_string": "d\ne" }
            ]
        }),
    )
    .unwrap();
    assert_eq!(multi.removed, 2);
    assert_eq!(multi.added, 3);

    let write = from_tool(
        "Write",
        &json!({ "file_path": "new.txt", "content": "one\ntwo" }),
    )
    .unwrap();
    assert_eq!(write.removed, 0);
    assert_eq!(write.added, 2);
    assert!(from_tool("Bash", &json!({ "command": "ls" })).is_none());
}

#[test]
fn caps_diff_at_max_lines() {
    let content = (0..60)
        .map(|i| format!("line {i}"))
        .collect::<Vec<_>>()
        .join("\n");
    let diff = from_tool(
        "Write",
        &json!({ "file_path": "big.txt", "content": content }),
    )
    .unwrap();
    assert!(diff.truncated);
    assert_eq!(diff.added, 60);
    assert_eq!(diff.lines.len(), MAX_DIFF_LINES);
}
