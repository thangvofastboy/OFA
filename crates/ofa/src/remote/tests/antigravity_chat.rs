use crate::remote::{
    chat::{self, ChatEntry, antigravity},
    last_reply,
};
use serde_json::{Value, json};
use std::fs;

fn lines(values: &[Value]) -> Vec<u8> {
    let mut out = Vec::new();
    for value in values {
        out.extend_from_slice(value.to_string().as_bytes());
        out.push(b'\n');
    }
    out
}

#[test]
fn parses_antigravity_transcript_user_assistant_tools_and_checkpoint() {
    let raw = lines(&[
        json!({
            "step_index": 0,
            "source": "USER_EXPLICIT",
            "type": "USER_INPUT",
            "status": "DONE",
            "content": "<USER_REQUEST>\nFix login bug\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\ntime\n</ADDITIONAL_METADATA>"
        }),
        json!({
            "step_index": 1,
            "source": "SYSTEM",
            "type": "SYSTEM_MESSAGE",
            "content": "internal system prompt"
        }),
        json!({
            "step_index": 2,
            "source": "MODEL",
            "type": "PLANNER_RESPONSE",
            "status": "DONE",
            "content": "Checking auth files.",
            "tool_calls": [
                { "name": "read_file", "args": { "Path": "\"/repo/auth.rs\"" } },
                { "name": "run_command", "args": { "CommandLine": "\"cargo test\"" } }
            ]
        }),
        json!({
            "step_index": 3,
            "source": "MODEL",
            "type": "GENERIC",
            "status": "DONE",
            "exit_code": 0
        }),
        json!({
            "step_index": 4,
            "source": "MODEL",
            "type": "GENERIC",
            "status": "ERROR",
            "exit_code": 1
        }),
        json!({
            "step_index": 5,
            "source": "SYSTEM",
            "type": "CHECKPOINT",
            "content": "compacted"
        }),
        json!({
            "step_index": 6,
            "source": "MODEL",
            "type": "PLANNER_RESPONSE",
            "status": "DONE",
            "created_at": "2026-12-16T10:00:00Z",
            "content": "Found the failure and patched it."
        }),
    ]);

    let feed = antigravity::parse(&raw);
    assert!(feed.revision.starts_with("agy-"));
    assert_eq!(
        feed.messages,
        vec![
            ChatEntry::User {
                text: "Fix login bug".into()
            },
            ChatEntry::Assistant {
                text: "Checking auth files.".into()
            },
            ChatEntry::Tool {
                name: "read_file".into(),
                detail: "/repo/auth.rs".into(),
                outcome: "done",
            },
            ChatEntry::Tool {
                name: "run_command".into(),
                detail: "cargo test".into(),
                outcome: "failed",
            },
            ChatEntry::Note {
                text: "Context compacted".into()
            },
            ChatEntry::Assistant {
                text: "Found the failure and patched it.".into()
            },
        ]
    );

    let reply = antigravity::parse_last_reply(&raw).unwrap();
    assert_eq!(reply.id, "agy-6");
    assert_eq!(reply.text, "Found the failure and patched it.");
    assert_eq!(reply.timestamp, "2026-12-16T10:00:00Z");
    assert!(!reply.truncated);
}

#[test]
fn read_pane_loads_antigravity_transcript_and_rejects_traversal() {
    let dir = tempfile::tempdir().unwrap();
    let id = "7db36ce6-3805-461e-bc28-25e3f10aeeb3";
    let logs = dir
        .path()
        .join(".gemini")
        .join("antigravity-cli")
        .join("brain")
        .join(id)
        .join(".system_generated")
        .join("logs");
    fs::create_dir_all(&logs).unwrap();
    fs::write(
        logs.join("transcript.jsonl"),
        lines(&[
            json!({ "source": "USER_EXPLICIT", "type": "USER_INPUT", "content": "<USER_REQUEST>\nhi\n</USER_REQUEST>" }),
            json!({ "step_index": 2, "source": "MODEL", "type": "PLANNER_RESPONSE", "status": "DONE", "content": "hello from agy" }),
        ]),
    )
    .unwrap();

    let pane = json!({
        "agent": "agy",
        "agent_session": {
            "agent": "agy",
            "kind": "id",
            "source": "herdr:antigravity_cli",
            "value": id
        }
    });
    let feed = chat::read_pane(&pane, &[], dir.path()).unwrap();
    assert_eq!(
        feed.messages,
        vec![
            ChatEntry::User { text: "hi".into() },
            ChatEntry::Assistant {
                text: "hello from agy".into()
            },
        ]
    );
    let reply = last_reply::read_pane(&pane, &[], dir.path()).unwrap();
    assert_eq!(reply.text, "hello from agy");

    let bad = json!({
        "agent": "agy",
        "agent_session": {
            "agent": "agy",
            "kind": "id",
            "source": "herdr:antigravity_cli",
            "value": "../escape"
        }
    });
    assert!(chat::read_pane(&bad, &[], dir.path()).is_err());
    assert!(!antigravity::is_valid_id("a/b"));
    assert!(!antigravity::is_valid_id(""));
}
