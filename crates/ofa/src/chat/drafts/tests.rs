// Adapted from Sheprd (Apache-2.0), revision 3689ee169e86: crates/sheprd-gpui/src/chat/drafts/tests.rs.
// Changes: places keyed by endpoint, pane and session; empty-field and oversized-file cases added.
#![allow(clippy::unwrap_used)]

use super::*;

fn place(pane: &str, session: &str) -> Place {
    Place::new("local", pane, session)
}

fn text<'a>(drafts: &'a Drafts, place: &Place) -> Option<&'a str> {
    drafts.text(place).map(|(text, _)| text)
}

#[test]
fn a_draft_belongs_to_its_session_and_sending_removes_it() {
    let mut drafts = Drafts::default();
    let seen = drafts.set(&place("p1", "s1"), "half a thought", None);
    assert!(seen.is_some());
    assert_eq!(text(&drafts, &place("p1", "s1")), Some("half a thought"));
    // Another session later in the same pane, as `/clear` starts, does not
    // get it, and the first session's draft stays.
    assert_eq!(text(&drafts, &place("p1", "s2")), None);
    assert_eq!(drafts.set(&place("p1", "s2"), "", None), None);
    assert_eq!(text(&drafts, &place("p1", "s1")), Some("half a thought"));
    assert!(
        drafts
            .marks
            .contains(&("local".to_owned(), "p1".to_owned()))
    );
    // The same text again changes nothing.
    drafts.dirty = false;
    assert_eq!(drafts.set(&place("p1", "s1"), "half a thought", seen), seen);
    assert!(!drafts.dirty);
    // Sending clears the composer, which removes the draft and its pencil.
    assert_eq!(drafts.set(&place("p1", "s1"), "  \n", seen), None);
    assert_eq!(text(&drafts, &place("p1", "s1")), None);
    assert!(drafts.marks.is_empty());
}

#[test]
fn a_composer_that_never_saw_the_newer_draft_cannot_clear_it() {
    let mut drafts = Drafts::default();
    // Both windows show the first text.
    let first = drafts.set(&place("p1", "s1"), "draft", None);
    // One window edits it further.
    let newer = drafts.set(&place("p1", "s1"), "draft, edited", first);
    assert_ne!(newer, first);
    // The other sends its older text: the newer draft stays.
    assert_eq!(drafts.set(&place("p1", "s1"), "", first), None);
    assert_eq!(text(&drafts, &place("p1", "s1")), Some("draft, edited"));
    // The window that wrote it may still send it.
    assert_eq!(drafts.set(&place("p1", "s1"), "", newer), None);
    assert_eq!(text(&drafts, &place("p1", "s1")), None);
}

#[test]
fn the_marks_are_shared_until_a_pencil_comes_or_goes() {
    let mut drafts = Drafts::default();
    let seen = drafts.set(&place("p1", "s1"), "h", None);
    let marks = drafts.marks.clone();
    let seen = drafts.set(&place("p1", "s1"), "he", seen);
    drafts.set(&place("p1", "s1"), "hey", seen);
    assert!(Arc::ptr_eq(&marks, &drafts.marks));
    // A second session in the same pane is the same pencil.
    drafts.set(&place("p1", "s2"), "x", None);
    assert!(Arc::ptr_eq(&marks, &drafts.marks));
    drafts.set(&place("p2", "s3"), "x", None);
    assert!(!Arc::ptr_eq(&marks, &drafts.marks));
    assert_eq!(drafts.marks.len(), 2);
}

#[test]
fn edits_wait_for_a_flush_before_reaching_the_writer() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE);
    let mut drafts = Drafts::at(Some(path.clone()));
    drafts.set(&place("p1", "s1"), "typed", None);
    assert!(drafts.dirty, "an edit is not written at once");
    drafts.flush();
    assert!(!drafts.dirty);
    drafts.finish();
    assert_eq!(
        text(&Drafts::at(Some(path)), &place("p1", "s1")),
        Some("typed")
    );
}

#[test]
fn drafts_are_bounded() {
    let mut drafts = Drafts::default();
    let long = "é".repeat(MAX_TEXT_BYTES);
    drafts.set(&place("p1", "s1"), &long, None);
    let kept = text(&drafts, &place("p1", "s1")).unwrap();
    assert!(kept.len() <= MAX_TEXT_BYTES && long.starts_with(kept));
    for index in 0..MAX_DRAFTS * 2 {
        drafts.set(&place(&format!("pane-{index}"), "s"), "text", None);
    }
    assert_eq!(drafts.drafts.len(), MAX_DRAFTS);
    // The least recently edited went first.
    assert_eq!(text(&drafts, &place("p1", "s1")), None);
    let field = "x".repeat(MAX_FIELD_BYTES + 1);
    assert_eq!(drafts.set(&place(&field, "s"), "text", None), None);
    assert_eq!(drafts.set(&place("p2", &field), "text", None), None);
    assert_eq!(drafts.set(&place("p2", ""), "text", None), None);
    assert_eq!(drafts.set(&Place::new("", "p2", "s"), "text", None), None);
    assert_eq!(text(&drafts, &place("p2", "")), None);
}

#[test]
fn drafts_and_their_versions_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE);
    let mut drafts = Drafts::at(Some(path.clone()));
    drafts.set(&place("p1", "s1"), "line one\nline two", None);
    let last = drafts.set(&place("p2", "s2"), "second", None);
    drafts.finish();
    let mut restored = Drafts::at(Some(path));
    assert_eq!(
        text(&restored, &place("p1", "s1")),
        Some("line one\nline two")
    );
    assert_eq!(
        restored.text(&place("p2", "s2")),
        Some(("second", last.unwrap()))
    );
    assert_eq!(restored.marks.len(), 2);
    // New edits keep counting from the saved ones.
    let next = restored.set(&place("p3", "s3"), "new", None);
    assert!(next > last);
}

#[test]
fn damaged_or_invalid_files_keep_nothing_wrong() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join(FILE);
    std::fs::write(&path, b"{not json").unwrap();
    assert!(Drafts::at(Some(path.clone())).drafts.is_empty());
    // A blank or empty-keyed draft is dropped, and of two in one place the
    // later wins; a draft without a version reads as version zero.
    std::fs::write(
        &path,
        br#"{"drafts":[
            {"endpoint":"local","pane":"p1","session":"s1","text":"old","version":4},
            {"endpoint":"local","pane":"p2","session":"s2","text":"  "},
            {"endpoint":"local","pane":"","session":"s3","text":"no pane"},
            {"endpoint":"local","pane":"p1","session":"s1","text":"new"}
        ]}"#,
    )
    .unwrap();
    let drafts = Drafts::at(Some(path.clone()));
    assert_eq!(drafts.drafts.len(), 1);
    assert_eq!(drafts.text(&place("p1", "s1")), Some(("new", 0)));
    assert_eq!(drafts.marks.len(), 1);
    // A file larger than the drafts can fill is not read.
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(MAX_FILE_BYTES + 1).unwrap();
    assert!(Drafts::at(Some(path)).drafts.is_empty());
}
