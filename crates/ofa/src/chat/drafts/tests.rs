#![allow(clippy::unwrap_used)]

use super::*;

fn place(endpoint: &str, pane: &str) -> Place {
    Place {
        endpoint: endpoint.into(),
        pane: pane.into(),
    }
}

#[test]
fn bounded_cuts_at_utf8_char_boundary() {
    let prefix = "a".repeat(MAX_TEXT_BYTES - 1);
    let text = format!("{prefix}é");
    assert!(text.len() > MAX_TEXT_BYTES);
    let cut = bounded(&text);
    assert_eq!(cut.len(), MAX_TEXT_BYTES - 1);
    assert!(std::str::from_utf8(cut.as_bytes()).is_ok());
}

#[test]
fn parse_dedupes_by_place_keeps_latest_and_drops_invalid() {
    let oversized_field = "x".repeat(MAX_FIELD_BYTES + 1);
    let json = serde_json::json!({
        "drafts": [
            { "place": { "endpoint": "local", "pane": "p1" }, "session": "s1", "text": "older", "version": 1 },
            { "place": { "endpoint": "local", "pane": "p2" }, "session": "s2", "text": "   ", "version": 2 },
            { "place": { "endpoint": "", "pane": "p3" }, "session": "s3", "text": "bad", "version": 3 },
            { "place": { "endpoint": "local", "pane": oversized_field }, "session": "s4", "text": "bad", "version": 4 },
            { "place": { "endpoint": "local", "pane": "p1" }, "session": "s1", "text": "newer", "version": 5 },
        ]
    });
    let drafts = parse(json.to_string().as_bytes()).unwrap();
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].text, "newer");
    assert_eq!(drafts[0].version, 5);
}

#[test]
fn set_evicts_oldest_past_max_and_respects_seen_version() {
    let mut store = Drafts::default();
    let seen = store.set(&place("local", "p1"), "s1", "hello", None);
    assert_eq!(seen, Some(1));
    assert!(store.marks.contains(&place("local", "p1")));

    // A stale composer that did not see version 1 cannot clear it.
    let cleared = store.set(&place("local", "p1"), "s1", "", None);
    assert_eq!(cleared, None);
    assert_eq!(store.text(&place("local", "p1"), "s1"), Some(("hello", 1)));

    // Seeing version 1 allows clearing.
    let cleared = store.set(&place("local", "p1"), "s1", "", seen);
    assert_eq!(cleared, None);
    assert_eq!(store.text(&place("local", "p1"), "s1"), None);
    assert!(!store.marks.contains(&place("local", "p1")));

    // Exceeding MAX_DRAFTS drops the oldest edited entries first.
    for idx in 0..=MAX_DRAFTS {
        store.set(
            &place("local", &format!("p{idx}")),
            "s",
            &format!("msg {idx}"),
            None,
        );
    }
    assert_eq!(store.drafts.len(), MAX_DRAFTS);
    assert_eq!(store.text(&place("local", "p0"), "s"), None);
    assert_eq!(
        store
            .text(&place("local", &format!("p{MAX_DRAFTS}")), "s")
            .map(|(t, _)| t),
        Some("msg 64")
    );
}

#[test]
fn load_and_save_round_trip_and_handle_corrupt_files() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE);
    std::fs::write(&path, b"{not json").unwrap();
    let mut corrupted = Drafts::at(Some(path.clone()));
    assert!(corrupted.drafts.is_empty());

    let p = place("local", "w1:p1");
    let v = corrupted.set(&p, "sess-1", "unsent thought", None);
    assert_eq!(v, Some(1));
    corrupted.finish();

    let reloaded = Drafts::at(Some(path));
    assert_eq!(reloaded.text(&p, "sess-1"), Some(("unsent thought", 1)));
    assert!(reloaded.marks.contains(&p));
}
