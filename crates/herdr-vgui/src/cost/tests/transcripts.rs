use super::*;
use scan::{Line, LineState, Source, Transcript};

fn transcript(source: Source, path: &Path) -> Transcript {
    Transcript {
        source,
        path: path.to_owned(),
        len: std::fs::metadata(path).unwrap().len(),
        modified: Some(1_000),
    }
}

#[test]
fn claude_assistant_lines_are_counted_and_the_rest_ignored_or_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("p/s.jsonl");
    let user = serde_json::json!({"type": "user", "cwd": "/work/app", "message": {"role": "user", "content": "hi"}}).to_string();
    let synthetic = claude("m0", "r0", "/work/app", "<synthetic>", [0, 0, 0, 0]);
    let broken = r#"{"type": "assistant", "usage": "#.to_owned();
    let counted = claude(
        "m1",
        "r1",
        "/work/app",
        "claude-sonnet-4-5-20250929",
        [10, 20, 30, 40],
    );
    write(&path, &[user, synthetic, broken, counted]);
    // A line still being written has no line break yet.
    append_partial(&path, r#"{"type":"assistant""#);

    let found = transcript(Source::Claude, &path);
    let chunk = scan::read(&found, None, 1 << 20).unwrap();
    assert_eq!(chunk.skipped, 1);
    assert_eq!(chunk.usage.len(), 1);
    let usage = &chunk.usage[0];
    assert_eq!(usage.dedupe_key, "claude:m1:r1");
    assert_eq!(usage.model, "claude-sonnet-4-5-20250929");
    assert_eq!(usage.cwd.as_deref(), Some("/work/app"));
    assert_eq!(usage.tokens, tokens(10, 20, 40, 30));
    assert_eq!(usage.at.unwrap().to_rfc3339(), "2026-10-17T08:00:00+00:00");
    // The partial line is left for the next read, which is still due.
    assert!(chunk.cursor.offset < found.len);
    assert_eq!(chunk.cursor.modified_at, None);
}

fn append_partial(path: &Path, text: &str) {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    write!(file, "{text}").unwrap();
}

#[test]
fn a_read_resumes_at_its_cursor_and_returns_only_new_lines() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.jsonl");
    write(
        &path,
        &[claude("m1", "r1", "/w", "claude-opus-5-5", [1, 2, 0, 0])],
    );
    let first = scan::read(&transcript(Source::Claude, &path), None, 1 << 20).unwrap();
    assert_eq!(first.usage.len(), 1);
    let found = transcript(Source::Claude, &path);
    assert_eq!(first.cursor.offset, found.len);
    assert_eq!(first.cursor.modified_at, Some(1_000));
    assert!(!found.changed_since(Some(&first.cursor)));

    append(
        &path,
        &[claude("m2", "r2", "/w", "claude-opus-5-5", [3, 4, 0, 0])],
    );
    let found = transcript(Source::Claude, &path);
    assert!(found.changed_since(Some(&first.cursor)));
    let second = scan::read(&found, Some(&first.cursor), 1 << 20).unwrap();
    let keys: Vec<_> = second.usage.iter().map(|u| u.dedupe_key.as_str()).collect();
    assert_eq!(keys, ["claude:m2:r2"]);
    assert_eq!(second.bytes, found.len - first.cursor.offset);
}

#[test]
fn a_transcript_that_shrank_is_read_again_from_its_start() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.jsonl");
    write(
        &path,
        &[claude("m1", "r1", "/w", "claude-opus-5-5", [1, 2, 0, 0])],
    );
    let cursor = Cursor {
        offset: 1 << 30,
        modified_at: None,
        state: Some(r#"{"skipping":true}"#.into()),
    };
    let chunk = scan::read(&transcript(Source::Claude, &path), Some(&cursor), 1 << 20).unwrap();
    assert_eq!(chunk.usage.len(), 1);
}

#[test]
fn a_line_longer_than_a_read_is_skipped_across_reads() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("s.jsonl");
    let huge = format!(r#"{{"type":"assistant","usage":"{}"}}"#, "x".repeat(2000));
    let after = claude("m1", "r1", "/w", "claude-opus-5-5", [1, 2, 0, 0]);
    write(&path, &[huge, after.clone()]);
    let found = transcript(Source::Claude, &path);
    let limit = 128;
    let mut cursor: Option<Cursor> = None;
    let mut usage = Vec::new();
    let mut skipped = 0;
    for _ in 0..20 {
        let chunk = scan::read(&found, cursor.as_ref(), limit.max(after.len() as u64 + 1)).unwrap();
        skipped += chunk.skipped;
        usage.extend(chunk.usage);
        let done = chunk.cursor.offset == found.len;
        cursor = Some(chunk.cursor);
        if done {
            break;
        }
    }
    assert_eq!(skipped, 1);
    assert_eq!(usage.len(), 1);
    assert_eq!(cursor.unwrap().offset, found.len);
}

#[test]
fn codex_counts_growth_of_its_running_totals_once() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("2026/10/17/rollout-x.jsonl");
    let empty = serde_json::json!({
        "timestamp": "2026-10-17T08:00:02.000Z",
        "type": "event_msg",
        "payload": {"type": "token_count", "info": null}
    })
    .to_string();
    write(
        &path,
        &[
            codex_meta("sess-1", "/work/codex"),
            codex_context("gpt-5-codex"),
            empty,
            codex_count([1000, 400, 50], [1000, 400, 50]),
            // Repeated unchanged, as Codex does with rate-limit updates.
            codex_count([1000, 400, 50], [1000, 400, 50]),
            codex_count([3000, 2400, 80], [2000, 2000, 30]),
            r#"{"type":"event_msg","payload":{"type":"token_count","info":"#.to_owned(),
        ],
    );
    let chunk = scan::read(&transcript(Source::Codex, &path), None, 1 << 20).unwrap();
    assert_eq!(chunk.skipped, 1);
    let found: Vec<_> = chunk
        .usage
        .iter()
        .map(|u| (u.dedupe_key.as_str(), u.model.as_str(), u.tokens))
        .collect();
    assert_eq!(
        found,
        [
            ("codex:sess-1:1050", "gpt-5-codex", tokens(600, 50, 400, 0)),
            ("codex:sess-1:3080", "gpt-5-codex", tokens(0, 30, 2000, 0)),
        ]
    );
    assert_eq!(chunk.usage[0].cwd.as_deref(), Some("/work/codex"));

    // The totals carry over in the cursor, so a resumed read adds only growth.
    append(&path, &[codex_count([3500, 2400, 90], [500, 0, 10])]);
    let next = scan::read(
        &transcript(Source::Codex, &path),
        Some(&chunk.cursor),
        1 << 20,
    )
    .unwrap();
    assert_eq!(next.usage.len(), 1);
    assert_eq!(next.usage[0].tokens, tokens(500, 10, 0, 0));
}

#[test]
fn codex_totals_that_start_over_count_the_last_turn() {
    let mut state = LineState {
        session: Some("s".into()),
        totals: serde_json::from_value(
            serde_json::json!({"input_tokens": 9000, "total_tokens": 9000}),
        )
        .ok(),
        ..LineState::default()
    };
    let line = codex_count([100, 0, 10], [100, 0, 10]);
    let Line::Usage(usage) = scan_codex(&line, &mut state) else {
        panic!("no usage");
    };
    assert_eq!(usage.tokens, tokens(100, 10, 0, 0));
    assert_eq!(usage.model, "unknown");
}

fn scan_codex(line: &str, state: &mut LineState) -> Line {
    // Through a one-line transcript, as the reader sees it.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("r.jsonl");
    write(&path, &[line.to_owned()]);
    let cursor = Cursor {
        offset: 0,
        modified_at: None,
        state: Some(serde_json::to_string(state).unwrap()),
    };
    let mut chunk = scan::read(&transcript(Source::Codex, &path), Some(&cursor), 1 << 20).unwrap();
    *state = serde_json::from_str(chunk.cursor.state.as_deref().unwrap()).unwrap();
    match chunk.usage.pop() {
        Some(usage) => Line::Usage(usage),
        None => Line::Other,
    }
}

#[test]
fn listing_finds_nested_transcripts_only_and_stops_at_its_limit() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("projects");
    write(&root.join("-work-app/a.jsonl"), &[String::new()]);
    write(
        &root.join("-work-app/b/subagents/c.jsonl"),
        &[String::new()],
    );
    write(&root.join("-work-app/notes.txt"), &[String::new()]);
    let mut found = Vec::new();
    scan::list(Source::Claude, &root, 10, &mut found);
    let mut names: Vec<_> = found
        .iter()
        .map(|t| t.path.file_name().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["a.jsonl", "c.jsonl"]);
    assert!(found.iter().all(|t| t.modified.is_some()));

    let mut limited = Vec::new();
    scan::list(Source::Claude, &root, 1, &mut limited);
    assert_eq!(limited.len(), 1);
    let mut none = Vec::new();
    scan::list(Source::Codex, &dir.path().join("missing"), 10, &mut none);
    assert!(none.is_empty());
}
