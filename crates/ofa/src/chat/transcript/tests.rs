#![allow(clippy::unwrap_used)]
use super::*;
use serde_json::json;
use std::io::Write as _;

fn line(value: Value) -> String {
    format!("{value}\n")
}

fn user(text: &str) -> String {
    line(json!({"type": "user", "message": {"role": "user", "content": text}}))
}

fn assistant(id: &str, blocks: Value) -> String {
    line(
        json!({"type": "assistant", "message": {"id": id, "role": "assistant", "content": blocks}}),
    )
}

fn conversation(lines: &[String]) -> (tempfile::TempDir, Conversation) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("session.jsonl");
    std::fs::write(&path, lines.concat()).unwrap();
    let mut conversation = Conversation::new(path);
    conversation.read().unwrap();
    (dir, conversation)
}

fn messages(conversation: &Conversation) -> Vec<Message> {
    conversation.messages().cloned().collect()
}

#[test]
fn a_turn_reads_as_the_users_words_the_tools_and_the_answer() {
    let (_dir, conversation) = conversation(&[
        user("s\u{1eed}a l\u{1ed7}i build"),
        assistant(
            "m1",
            json!([{"type": "thinking", "thinking": "hidden"},
                   {"type": "text", "text": "Let me look."}]),
        ),
        assistant(
            "m1",
            json!([{"type": "tool_use", "id": "t1", "name": "Bash",
                    "input": {"command": "cargo build\n--release", "description": "Build"}}]),
        ),
        line(
            json!({"type": "user", "message": {"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "t1", "content": "ok", "is_error": false}]}}),
        ),
        assistant(
            "m2",
            json!([{"type": "text", "text": "Fixed."}, {"type": "text", "text": "Done."}]),
        ),
    ]);
    assert_eq!(
        messages(&conversation),
        [
            Message::User("s\u{1eed}a l\u{1ed7}i build".into()),
            Message::Assistant("Let me look.".into()),
            Message::Tool {
                name: "Bash".into(),
                detail: "cargo build".into(),
                diff: None,
                outcome: Outcome::Done,
            },
            Message::Assistant("Fixed.\n\nDone.".into()),
        ]
    );
}

#[test]
fn a_failed_tool_is_marked_and_a_running_one_stays_running() {
    let (_dir, conversation) = conversation(&[
        assistant(
            "m1",
            json!([{"type": "tool_use", "id": "a", "name": "Read", "input": {"file_path": "/x.rs"}},
                   {"type": "tool_use", "id": "b", "name": "Edit", "input": {"file_path": "/y.rs"}}]),
        ),
        line(json!({"type": "user", "message": {"content": [
            {"type": "tool_result", "tool_use_id": "a", "is_error": true}]}})),
    ]);
    let outcomes: Vec<_> = conversation
        .messages()
        .map(|message| match message {
            Message::Tool { outcome, .. } => *outcome,
            _ => panic!("{message:?}"),
        })
        .collect();
    assert_eq!(outcomes, [Outcome::Failed, Outcome::Running]);
}

#[test]
fn claude_codes_own_wrappers_side_chains_and_meta_lines_are_not_messages() {
    let (_dir, conversation) = conversation(&[
        user("<command-name>/model</command-name>\n<command-args>opus</command-args>"),
        user("<local-command-stdout>Set model</local-command-stdout>"),
        line(json!({"type": "user", "isMeta": true, "message": {"content": "Caveat: hidden"}})),
        line(json!({"type": "user", "isSidechain": true, "message": {"content": "subagent"}})),
        user("[Request interrupted by user]"),
        line(json!({"type": "summary", "summary": "x"})),
        "not json\n".into(),
        line(json!({"type": "assistant", "message": "odd"})),
    ]);
    assert_eq!(
        messages(&conversation),
        [
            Message::Note("/model opus".into()),
            Message::Note("Request interrupted by user".into()),
        ]
    );
}

#[test]
fn text_is_cleaned_and_bounded() {
    let long = "x".repeat(MAX_CHARS + 50);
    let (_dir, conversation) = conversation(&[user("a\u{202e}b\u{1b}[31mc\td"), user(&long)]);
    let messages = messages(&conversation);
    assert_eq!(messages[0], Message::User("ab[31mc d".into()));
    let Message::User(text) = &messages[1] else {
        panic!();
    };
    assert_eq!(text.chars().count(), MAX_CHARS + 1);
    assert!(text.ends_with('\u{2026}'));
}

#[test]
fn reads_resume_where_they_stopped_and_finish_a_cut_line() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.jsonl");
    let first = user("one");
    let second = user("two");
    let (head, tail) = second.split_at(10);
    std::fs::write(&path, format!("{first}{head}")).unwrap();
    let mut conversation = Conversation::new(path.clone());
    assert!(conversation.read().unwrap());
    assert_eq!(messages(&conversation), [Message::User("one".into())]);
    assert!(!conversation.read().unwrap(), "nothing new");
    let mut file = std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap();
    file.write_all(tail.as_bytes()).unwrap();
    assert!(conversation.read().unwrap());
    assert_eq!(
        messages(&conversation),
        [Message::User("one".into()), Message::User("two".into())]
    );
    // A file replaced by a shorter one is read again from its start.
    std::fs::write(&path, user("fresh")).unwrap();
    conversation.read().unwrap();
    assert_eq!(messages(&conversation), [Message::User("fresh".into())]);
    // Its message is numbered after the two before, not as the first again.
    assert_eq!(conversation.first(), 2);
}

#[test]
fn only_the_newest_messages_are_kept() {
    let lines: Vec<String> = (0..MAX_MESSAGES + 10)
        .map(|i| user(&format!("m{i}")))
        .collect();
    let (_dir, conversation) = conversation(&lines);
    assert_eq!(conversation.messages().len(), MAX_MESSAGES);
    assert_eq!(
        conversation.messages().next(),
        Some(&Message::User("m10".into()))
    );
}

#[test]
fn a_session_is_found_by_its_working_directory() {
    let home = tempfile::tempdir().unwrap();
    assert_eq!(
        project_folder(home.path(), "/home/me/my.app"),
        home.path().join(".claude/projects/-home-me-my-app")
    );
    assert!(newest_session(home.path(), "/home/me/my.app").is_none());
    let folder = project_folder(home.path(), "/home/me/my.app");
    std::fs::create_dir_all(folder.join("subagents")).unwrap();
    let at = |name: &str, seconds: u64| {
        let file = File::create(folder.join(name)).unwrap();
        let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(seconds);
        file.set_modified(when).unwrap();
    };
    at("new.jsonl", 2_000_000_000);
    at("old.jsonl", 1_000_000_000);
    std::fs::write(folder.join("notes.txt"), "").unwrap();
    assert_eq!(
        newest_session(home.path(), "/home/me/my.app"),
        Some(folder.join("new.jsonl"))
    );
}
