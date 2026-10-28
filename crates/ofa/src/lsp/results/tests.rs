#![allow(clippy::unwrap_used)]
use super::*;
use serde_json::json;

#[test]
fn hover_text_drops_fences_and_control_characters() {
    let result = json!({"contents": {"kind": "markdown", "value": "```rust\nfn main()\n```\nRuns \u{202e}it."}});
    assert_eq!(hover(&result).unwrap(), "fn main()\nRuns it.");
    let parts = json!({"contents": ["one", {"language": "rust", "value": "two"}]});
    assert_eq!(hover(&parts).unwrap(), "one\n\ntwo");
    assert_eq!(hover(&json!({"contents": ""})), None);
}

#[test]
fn references_are_sorted_and_deduplicated() {
    let place = |line: u64| json!({"uri": "file:///p/a.rs", "range": {"start": {"line": line, "character": 2}, "end": {"line": line, "character": 4}}});
    let found = locations(&json!([place(9), place(1), place(9), {"uri": "nonsense"}]));
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].line, 1);
    assert_eq!(found[0].path, PathBuf::from("/p/a.rs"));
}

#[test]
fn workspace_edits_read_both_forms() {
    let range = json!({"start": {"line": 0, "character": 0}, "end": {"line": 0, "character": 3}});
    let edit = json!({
        "changes": {"file:///p/a.rs": [{"range": range, "newText": "new"}]},
        "documentChanges": [
            {"textDocument": {"uri": "file:///p/b.rs", "version": 1}, "edits": [{"range": range, "newText": "x"}]},
            {"kind": "create", "uri": "file:///p/c.rs"}
        ]
    });
    let files = workspace_edit(&edit);
    assert_eq!(files.len(), 2);
    let placed = files[&PathBuf::from("/p/a.rs")].placed(&Lines::new("old text"), Encoding::Utf16);
    assert_eq!(placed, [(0..3, "new".to_owned())]);
}

#[test]
fn signatures_mark_the_active_parameter() {
    let by_name = json!({"signatures": [{"label": "f(a: i32, b: i32)", "parameters": [{"label": "a: i32"}, {"label": "b: i32"}]}], "activeParameter": 1});
    let signature = signature(&by_name).unwrap();
    assert_eq!(&signature.label[signature.active.unwrap()], "b: i32");
    let by_offset = json!({"signatures": [{"label": "g(x)", "parameters": [{"label": [2, 3]}], "activeParameter": 0}]});
    assert_eq!(super::signature(&by_offset).unwrap().active, Some(2..3));
    assert_eq!(super::signature(&json!({"signatures": []})), None);
}

#[test]
fn code_actions_put_the_preferred_first_and_keep_commands() {
    let result = json!([
        {"title": "Extract", "edit": {"changes": {}}},
        {"title": "Fix it", "edit": {"changes": {}}, "isPreferred": true},
        {"title": "Run", "command": "do.it", "arguments": [1]},
        {"title": "Nothing"}
    ]);
    let actions = code_actions(&result);
    let titles: Vec<&str> = actions.iter().map(|action| action.title.as_str()).collect();
    assert_eq!(titles, ["Fix it", "Extract", "Run"]);
    let run = execute(actions[2].command.as_ref().unwrap()).unwrap();
    assert_eq!(run, json!({"command": "do.it", "arguments": [1]}));
    let diagnostics = json!({"diagnostics": [
        {"range": {"start": {"line": 3, "character": 0}, "end": {"line": 3, "character": 1}}},
        {"range": {"start": {"line": 9, "character": 0}, "end": {"line": 9, "character": 1}}}
    ]});
    assert_eq!(diagnostics_on(&diagnostics, 2, 4).len(), 1);
}
