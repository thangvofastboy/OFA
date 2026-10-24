use super::*;
use crate::ledger::{Cursor, Tokens};
use std::path::Path;

mod attribution;
mod prices;
mod remote_hosts;
mod scanner;
mod transcripts;

/// One Claude Code assistant line, as it writes them.
fn claude(id: &str, request: &str, cwd: &str, model: &str, tokens: [u64; 4]) -> String {
    serde_json::json!({
        "parentUuid": null,
        "cwd": cwd,
        "sessionId": "s1",
        "type": "assistant",
        "timestamp": "2026-10-17T08:00:00.000Z",
        "requestId": request,
        "message": {
            "id": id,
            "type": "message",
            "role": "assistant",
            "model": model,
            "content": [{"type": "text", "text": "Done."}],
            "usage": {
                "input_tokens": tokens[0],
                "output_tokens": tokens[1],
                "cache_creation_input_tokens": tokens[2],
                "cache_read_input_tokens": tokens[3],
                "service_tier": "standard"
            }
        }
    })
    .to_string()
}

fn codex_meta(session: &str, cwd: &str) -> String {
    serde_json::json!({
        "timestamp": "2026-10-17T08:00:00.000Z",
        "type": "session_meta",
        "payload": {"id": session, "cwd": cwd, "originator": "codex_cli_rs"}
    })
    .to_string()
}

fn codex_context(model: &str) -> String {
    serde_json::json!({
        "timestamp": "2026-10-17T08:00:01.000Z",
        "type": "turn_context",
        "payload": {"cwd": "/work/codex", "model": model, "approval_policy": "on-request"}
    })
    .to_string()
}

/// A `token_count` event with running totals `[input, cached, output]`.
fn codex_count(total: [u64; 3], last: [u64; 3]) -> String {
    let usage = |[input, cached, output]: [u64; 3]| {
        serde_json::json!({
            "input_tokens": input,
            "cached_input_tokens": cached,
            "output_tokens": output,
            "reasoning_output_tokens": 0,
            "total_tokens": input + output
        })
    };
    serde_json::json!({
        "timestamp": "2026-10-17T08:00:02.000Z",
        "type": "event_msg",
        "payload": {
            "type": "token_count",
            "info": {"total_token_usage": usage(total), "last_token_usage": usage(last)},
            "rate_limits": null
        }
    })
    .to_string()
}

fn write(path: &Path, lines: &[String]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut text = lines.join("\n");
    text.push('\n');
    std::fs::write(path, text).unwrap();
}

fn append(path: &Path, lines: &[String]) {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    for line in lines {
        writeln!(file, "{line}").unwrap();
    }
}

fn tokens(input: u64, output: u64, cache_read: u64, cache_write: u64) -> Tokens {
    Tokens {
        input,
        output,
        cache_read,
        cache_write,
    }
}

#[test]
fn amounts_and_counts_read_shortly() {
    assert_eq!(usd(0), "$0.00");
    assert_eq!(usd(-5), "$0.00");
    assert_eq!(usd(9_999), "<$0.01");
    assert_eq!(usd(1_234_560_000), "$1,234.56");
    assert_eq!(usd(1_234_567), "$1.23");
    assert_eq!(super::tokens(950), "950");
    assert_eq!(super::tokens(12_345), "12.3k");
    assert_eq!(super::tokens(4_500_000), "4.5M");
    assert_eq!(super::tokens(2_000_000_000), "2.0B");
}

#[test]
fn a_cursor_with_nothing_new_is_unchanged() {
    let transcript = scan::Transcript {
        source: scan::Source::Claude,
        path: "/x.jsonl".into(),
        len: 10,
        modified: Some(5),
    };
    let cursor = Cursor {
        offset: 10,
        modified_at: Some(5),
        state: None,
    };
    assert!(!transcript.changed_since(Some(&cursor)));
    assert!(transcript.changed_since(None));
    let behind = Cursor {
        offset: 4,
        ..cursor.clone()
    };
    assert!(transcript.changed_since(Some(&behind)));
    let touched = Cursor {
        modified_at: Some(4),
        ..cursor
    };
    assert!(transcript.changed_since(Some(&touched)));
}
