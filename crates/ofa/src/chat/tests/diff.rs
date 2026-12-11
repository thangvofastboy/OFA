//! Tool diffs: what each editing tool's input shows, the bounds, untrusted
//! text, and a row that opens to its lines and closes again.
use super::*;
use crate::chat::diff::{Diff, MAX_CHARS, MAX_LINES, Sign};

fn lines(diff: &Diff) -> Vec<(Sign, &str)> {
    diff.lines
        .iter()
        .map(|(sign, text)| (*sign, text.as_str()))
        .collect()
}

#[test]
fn an_edit_shows_its_changed_lines_without_the_common_ones() {
    let diff = Diff::of(
        "Edit",
        &json!({ "old_string": "fn a() {\n    old();\n}", "new_string": "fn a() {\n    new();\n    more();\n}" }),
    )
    .unwrap();
    assert_eq!(
        lines(&diff),
        [
            (Sign::Removed, "    old();"),
            (Sign::Added, "    new();"),
            (Sign::Added, "    more();"),
        ]
    );
    assert_eq!((diff.added, diff.removed, diff.clipped), (2, 1, false));
}

#[test]
fn a_multi_edit_adds_up_and_other_tools_have_none() {
    let diff = Diff::of(
        "MultiEdit",
        &json!({ "edits": [
            { "old_string": "a", "new_string": "b" },
            { "old_string": "c\nd", "new_string": "d" },
        ] }),
    )
    .unwrap();
    assert_eq!((diff.added, diff.removed), (1, 2));
    assert_eq!(Diff::of("Bash", &json!({ "command": "ls" })), None);
    assert_eq!(Diff::of("Edit", &json!({ "old_string": 3 })), None);
}

#[test]
fn a_large_edit_shows_only_its_counts_and_a_write_its_first_lines() {
    let old: Vec<String> = (0..30).map(|n| format!("old {n}")).collect();
    let new: Vec<String> = (0..20).map(|n| format!("new {n}")).collect();
    let diff = Diff::of(
        "Edit",
        &json!({ "old_string": old.join("\n"), "new_string": new.join("\n") }),
    )
    .unwrap();
    assert_eq!((diff.added, diff.removed), (20, 30));
    assert!(diff.clipped);
    assert!(diff.lines.is_empty());
    let content: Vec<String> = (0..120).map(|n| format!("line {n}")).collect();
    let write = Diff::of("Write", &json!({ "content": content.join("\n") })).unwrap();
    assert_eq!(write.added, 120);
    assert_eq!(write.lines.len(), MAX_LINES);
    assert!(write.clipped);
}

#[test]
fn text_is_cleaned_and_bounded_in_characters() {
    let long = "x".repeat(5_000);
    let content = format!("\u{1b}[2J\u{202e}evil\tend\n{long}\n{long}\n{long}");
    let diff = Diff::of("Write", &json!({ "content": content })).unwrap();
    assert_eq!(diff.lines[0].1, "[2Jevil end");
    let kept: usize = diff
        .lines
        .iter()
        .map(|(_, text)| text.chars().count())
        .sum();
    assert!(kept <= MAX_CHARS);
}

#[test]
fn the_transcript_keeps_an_edits_diff_on_its_tool_message() {
    let home = tempfile::tempdir().unwrap();
    let path = session(
        home.path(),
        &[json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": "t", "name": "Edit",
             "input": {"file_path": "/work/app/a.rs", "old_string": "a", "new_string": "b"}}]}})],
    );
    let mut conversation = transcript::Conversation::new(path);
    conversation.read().unwrap();
    let diff = conversation.messages().find_map(|message| match message {
        transcript::Message::Tool { diff, .. } => diff.clone(),
        _ => None,
    });
    assert_eq!(diff.map(|diff| (diff.added, diff.removed)), Some((1, 1)));
}

#[gpui::test]
fn a_tool_row_opens_to_its_diff_and_closes_again(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    session(
        home.path(),
        &[json!({"type": "assistant", "message": {"content": [
            {"type": "tool_use", "id": "t", "name": "Edit",
             "input": {"file_path": "/work/app/a.rs", "old_string": "a", "new_string": "b"}}]}})],
    );
    let (view, cx) = window(cx, home.path(), Interface::App, "idle");
    tick(&view, cx);
    assert!(cx.debug_bounds("chat-diff").is_none());
    let row = cx.debug_bounds("chat-tool-diff").unwrap();
    cx.simulate_click(row.center(), gpui::Modifiers::default());
    tick(&view, cx);
    assert!(cx.debug_bounds("chat-diff").is_some());
    // The list keeps to its bottom, so the row moved up as it grew.
    let row = cx.debug_bounds("chat-tool-diff").unwrap();
    cx.simulate_click(row.center(), gpui::Modifiers::default());
    tick(&view, cx);
    assert!(cx.debug_bounds("chat-diff").is_none());
}

/// A newer session, as `/clear` starts, numbers its messages from the start
/// again, so a diff open in the old one must not open the new one's row.
#[gpui::test]
fn a_newer_session_opens_with_every_diff_closed(cx: &mut TestAppContext) {
    let home = tempfile::tempdir().unwrap();
    let edit = json!({"type": "assistant", "message": {"content": [
        {"type": "tool_use", "id": "t", "name": "Edit",
         "input": {"file_path": "/work/app/a.rs", "old_string": "a", "new_string": "b"}}]}});
    let first = session(home.path(), std::slice::from_ref(&edit));
    let (view, cx) = window(cx, home.path(), Interface::App, "idle");
    tick(&view, cx);
    let row = cx.debug_bounds("chat-tool-diff").unwrap();
    cx.simulate_click(row.center(), gpui::Modifiers::default());
    tick(&view, cx);
    assert!(cx.debug_bounds("chat-diff").is_some());
    let newer = first.with_file_name("t.jsonl");
    std::fs::write(&newer, format!("{edit}\n")).unwrap();
    let later = std::time::SystemTime::now() + Duration::from_secs(60);
    std::fs::File::options()
        .write(true)
        .open(&newer)
        .unwrap()
        .set_modified(later)
        .unwrap();
    tick(&view, cx);
    assert!(cx.debug_bounds("chat-tool-diff").is_some());
    assert!(cx.debug_bounds("chat-diff").is_none());
}
