use super::*;
use crate::agent_message::log::{Entry, Log, MAX_ENTRIES, Outcome};

#[test]
fn the_log_keeps_the_newest_entries_in_order() {
    let mut log = Log::default();
    for number in 0..MAX_ENTRIES + 5 {
        log.push(Entry::new(
            Some("a"),
            "b",
            &number.to_string(),
            Outcome::Sent,
            None,
        ));
    }
    assert_eq!(log.entries().len(), MAX_ENTRIES);
    assert_eq!(log.entries()[0].text, "5");
    assert_eq!(
        log.entries().last().unwrap().text,
        (MAX_ENTRIES + 4).to_string()
    );
}

#[test]
fn an_entry_drops_control_characters_and_bounds_its_text() {
    let entry = Entry::new(
        Some("a\u{7}"),
        "b",
        &format!("x\u{1b}[31m{}", "y".repeat(900)),
        Outcome::Refused,
        Some("n".repeat(900)),
    );
    assert_eq!(entry.from.as_deref(), Some("a"));
    assert!(!entry.text.contains('\u{1b}'));
    assert!(entry.text.chars().count() <= 500);
    assert_eq!(entry.note.unwrap().chars().count(), 200);
    assert_eq!(Outcome::Auto.as_str(), "auto");
}
