use super::*;

fn library() -> (tempfile::TempDir, Library) {
    let dir = tempfile::tempdir().unwrap();
    let library = Library::at(dir.path().join("notebook"));
    (dir, library)
}

#[test]
fn a_note_is_a_markdown_file_that_reads_back() {
    let (_dir, library) = library();
    let made = library
        .create(
            Kind::Prompt,
            "Review checklist",
            "Check tests.\nCheck docs.",
        )
        .unwrap();
    assert!(made.id.starts_with("review-checklist-"));
    assert!(valid_id(&made.id));
    let text = std::fs::read_to_string(library.path_of(&made.id).unwrap()).unwrap();
    assert!(text.starts_with("---\nkind: prompt\ntitle: Review checklist\n"));
    assert!(text.ends_with("Check tests.\nCheck docs.\n"));
    // The body reads back as the file holds it: its text and one final newline.
    let read = library.get(&made.id).unwrap();
    assert_eq!(read.body, "Check tests.\nCheck docs.\n");
    assert_eq!(
        (read.id, read.kind, read.title),
        (made.id.clone(), made.kind, made.title)
    );
}

#[test]
fn a_note_without_a_title_takes_its_first_line() {
    let (_dir, library) = library();
    let made = library
        .create(Kind::Task, "", "\n# Ship the release\nthen tell people")
        .unwrap();
    assert_eq!(made.title, "Ship the release");
    assert!(made.id.starts_with("ship-the-release-"));
}

#[test]
fn a_file_written_by_hand_without_a_header_is_still_a_note() {
    let (_dir, library) = library();
    std::fs::create_dir_all(library.dir()).unwrap();
    std::fs::write(library.dir().join("todo.md"), "# Buy milk\r\nand bread\r\n").unwrap();
    let note = library.get("todo").unwrap();
    assert_eq!((note.kind, note.title.as_str()), (Kind::Note, "Buy milk"));
    assert_eq!(note.body, "# Buy milk\nand bread\n");
    assert_eq!(note.preview(), "and bread");
}

#[test]
fn empty_and_oversized_notes_are_refused() {
    let (_dir, library) = library();
    assert!(matches!(
        library.create(Kind::Note, " ", "\n\n"),
        Err(Error::Empty)
    ));
    let long_title = "x".repeat(MAX_TITLE + 1);
    assert!(matches!(
        library.create(Kind::Note, &long_title, "a"),
        Err(Error::TitleTooLong { .. })
    ));
    let big = "y".repeat(MAX_BODY + 1);
    assert!(matches!(
        library.create(Kind::Note, "t", &big),
        Err(Error::BodyTooLong { .. })
    ));
    assert!(library.list().unwrap().is_empty(), "nothing was written");
}

#[test]
fn ids_cannot_reach_outside_the_folder() {
    let (_dir, library) = library();
    for id in ["", "../x", "a/b", ".hidden", "-x", "UPPER", "a b"] {
        assert!(
            matches!(library.get(id), Err(Error::InvalidId(_))),
            "{id:?}"
        );
        assert!(
            matches!(library.delete(id), Err(Error::InvalidId(_))),
            "{id:?}"
        );
    }
    assert!(matches!(
        library.get("missing"),
        Err(Error::NotFound { .. })
    ));
}

#[test]
fn editing_keeps_the_rest_and_moves_a_note_to_the_top() {
    let (_dir, library) = library();
    let first = library.create(Kind::Task, "First", "a").unwrap();
    let second = library.create(Kind::Note, "Second", "b").unwrap();
    let done = library.edit(&first.id, |note| note.done = true).unwrap();
    assert!(done.done && done.kind == Kind::Task && done.title == "First");
    let pinned = library.edit(&second.id, |note| note.pinned = true).unwrap();
    let order: Vec<_> = library.list().unwrap().into_iter().map(|n| n.id).collect();
    assert_eq!(order, [pinned.id, done.id], "pinned first");
}

#[test]
fn search_needs_every_word_in_the_title_text_or_kind() {
    let (_dir, library) = library();
    let note = library
        .create(Kind::Prompt, "Refactor helper", "split the parser")
        .unwrap();
    for hit in ["parser", "REFACTOR split", "prompt", ""] {
        assert!(note.matches(hit), "{hit}");
    }
    assert!(!note.matches("parser tests"));
}

#[test]
fn delete_removes_only_that_note_and_a_missing_folder_is_empty() {
    let (_dir, library) = library();
    assert!(library.list().unwrap().is_empty());
    let a = library.create(Kind::Note, "A", "1").unwrap();
    let b = library.create(Kind::Note, "B", "2").unwrap();
    library.delete(&a.id).unwrap();
    assert_eq!(library.list().unwrap().len(), 1);
    assert_eq!(library.get(&b.id).unwrap().title, "B");
    assert!(matches!(library.delete(&a.id), Err(Error::NotFound { .. })));
}

#[test]
fn kinds_parse_by_name_only() {
    assert_eq!(Kind::parse(" Prompt ").unwrap(), Kind::Prompt);
    assert!(matches!(Kind::parse("memo"), Err(Error::UnknownKind(_))));
}

#[test]
fn the_pinned_note_survives_a_folder_larger_than_the_limit() {
    let (_dir, library) = library();
    let pinned = library.create(Kind::Note, "Keep me", "text").unwrap();
    library.edit(&pinned.id, |note| note.pinned = true).unwrap();
    for n in 0..MAX_NOTES {
        std::fs::write(library.dir().join(format!("filler-{n}.md")), "filler\n").unwrap();
    }
    let listed = library.list().unwrap();
    assert_eq!(listed.len(), MAX_NOTES);
    assert_eq!(listed[0].id, pinned.id);
}
