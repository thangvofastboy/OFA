use super::*;

#[test]
fn every_kind_parses_from_its_name_and_round_trips() {
    for kind in Kind::ALL {
        assert_eq!(Kind::parse(kind.as_str()), Some(*kind));
        let json = serde_json::to_string(kind).unwrap();
        assert_eq!(json, format!("\"{kind}\""));
        assert_eq!(serde_json::from_str::<Kind>(&json).unwrap(), *kind);
    }
    assert_eq!(Kind::parse("Gotcha"), None);
    assert_eq!(Kind::parse("rule"), None);
    assert_eq!(Kind::default(), Kind::Fact);
    let names: Vec<_> = Kind::ALL.iter().map(|kind| kind.as_str()).collect();
    assert_eq!(Kind::LISTED, names.join(", "));
}

#[test]
fn a_lesson_keeps_the_kind_it_was_first_recorded_as() {
    let mut lessons = Lessons::default();
    assert_eq!(
        lessons
            .add("cargo test needs --locked in CI", Kind::Gotcha)
            .unwrap()
            .kind,
        Kind::Gotcha
    );
    let again = lessons
        .add("cargo test needs --locked in CI", Kind::Fact)
        .unwrap();
    assert_eq!((again.kind, again.confidence), (Kind::Gotcha, 60));
}

#[test]
fn a_file_written_before_kinds_and_pins_still_loads() {
    let old = r#"{"items":[{"confidence":60,"seen":2,"text":"run cargo fmt first"}]}"#;
    let lessons: Lessons = serde_json::from_str(old).unwrap();
    let lesson = &lessons.items()[0];
    assert_eq!((lesson.kind, lesson.pinned), (Kind::Fact, false));
    assert_eq!(lesson.text, "run cargo fmt first");
    // What it writes back an older OFA still reads: it ignores the new fields.
    let written = serde_json::to_value(&lessons).unwrap();
    assert_eq!(written["items"][0]["kind"], "fact");
    assert_eq!(written["items"][0]["pinned"], false);
    assert_eq!(written["items"][0]["confidence"], 60);
}

#[test]
fn a_kind_from_a_newer_ofa_reads_as_a_fact_rather_than_losing_the_file() {
    let newer = r#"{"items":[{"confidence":60,"kind":"warning","seen":2,"text":"keep me"}]}"#;
    let lessons: Lessons = serde_json::from_str(newer).unwrap();
    assert_eq!(lessons.items()[0].kind, Kind::Fact);
    assert_eq!(lessons.items()[0].text, "keep me");
}

#[test]
fn editing_keeps_kind_confidence_and_pin_and_refuses_a_duplicate() {
    let mut lessons = Lessons::default();
    lessons.add("first", Kind::Decision).unwrap();
    lessons.add("first", Kind::Decision).unwrap();
    lessons.add("second", Kind::Fact).unwrap();
    lessons.set_pinned(1, true).unwrap();
    let edited = lessons.edit(1, "First,  reworded").unwrap();
    assert_eq!(edited.text, "First, reworded");
    assert_eq!(
        (edited.kind, edited.confidence, edited.pinned),
        (Kind::Decision, 60, true)
    );
    assert!(matches!(
        lessons.edit(2, "FIRST, reworded"),
        Err(Error::Duplicate(1))
    ));
    assert!(matches!(lessons.edit(3, "third"), Err(Error::NoLesson(3))));
    assert_eq!(
        lessons.edit(1, "first, Reworded").unwrap().text,
        "first, Reworded"
    );
}
