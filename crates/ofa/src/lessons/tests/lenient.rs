use super::*;
use serde_json::json;

#[test]
fn a_damaged_field_reads_as_its_default_and_unknown_fields_survive_a_write() {
    let file = json!({
        "version": 2,
        "items": [
            { "confidence": 300, "kind": null, "pinned": "yes", "seen": -1, "text": "one", "source": "agent" },
            { "confidence": "high", "kind": 7, "seen": 5_000_000_000_u64, "text": "two" },
            { "confidence": 50, "seen": 1 },
        ],
    });
    let lessons: Lessons = serde_json::from_value(file).unwrap();
    let items = lessons.items();
    assert_eq!(items.len(), 2, "the lesson without text is left out");
    assert_eq!(
        (
            items[0].confidence,
            items[0].kind,
            items[0].pinned,
            items[0].seen
        ),
        (CEILING, Kind::Fact, false, 1)
    );
    assert_eq!(
        (items[1].confidence, items[1].kind, items[1].seen),
        (START, Kind::Fact, u32::MAX)
    );
    let written = serde_json::to_value(&lessons).unwrap();
    assert_eq!(written["version"], 2);
    assert_eq!(written["items"][0]["source"], "agent");
    let again: Lessons = serde_json::from_value(written).unwrap();
    assert_eq!(again, lessons);
}

#[test]
fn an_older_file_without_the_newer_fields_still_reads() {
    let file = json!({ "items": [{ "confidence": 60, "seen": 2, "text": "old" }] });
    let lessons: Lessons = serde_json::from_value(file).unwrap();
    let lesson = &lessons.items()[0];
    assert_eq!(
        (lesson.confidence, lesson.kind, lesson.pinned, lesson.seen),
        (60, Kind::Fact, false, 2)
    );
}
