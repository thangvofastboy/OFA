use crate::orchestrator::seen::Seen;
use chrono::{DateTime, Utc};

fn at(text: &str) -> DateTime<Utc> {
    DateTime::parse_from_rfc3339(text)
        .unwrap()
        .with_timezone(&Utc)
}

#[test]
fn nothing_is_unread_until_the_first_visit_is_counted() {
    let mut seen = Seen::default();
    assert!(!seen.is_unread("a", at("2026-10-01T00:00:00Z")));
    seen.start([("a".to_owned(), at("2026-10-01T00:00:00Z"))]);
    assert!(seen.started());
    assert!(!seen.is_unread("a", at("2026-10-01T00:00:00Z")));
    assert!(
        seen.is_unread("new", at("2026-10-02T00:00:00Z")),
        "a later item"
    );
}

#[test]
fn a_change_after_it_was_seen_makes_an_item_unread_until_it_is_opened() {
    let mut seen = Seen::default();
    seen.start([("a".to_owned(), at("2026-10-01T00:00:00Z"))]);
    assert!(seen.is_unread("a", at("2026-10-03T00:00:00Z")));
    seen.mark_read("a", at("2026-10-03T00:00:00Z"));
    assert!(!seen.is_unread("a", at("2026-10-03T00:00:00Z")));
}

#[test]
fn marking_unread_holds_until_it_is_opened_again() {
    let mut seen = Seen::default();
    let updated = at("2026-10-01T00:00:00Z");
    seen.start([("a".to_owned(), updated)]);
    seen.mark_unread("a", updated);
    assert!(seen.is_unread("a", updated));
    seen.mark_read("a", updated);
    assert!(!seen.is_unread("a", updated));
}

#[test]
fn the_list_stays_bounded_and_survives_a_round_trip() {
    let mut seen = Seen::default();
    let base = at("2026-01-01T00:00:00Z");
    seen.start((0..5100).map(|n| (format!("k{n}"), base + chrono::Duration::seconds(n))));
    let json = serde_json::to_string(&seen).unwrap();
    let back: Seen = serde_json::from_str(&json).unwrap();
    assert_eq!(back, seen);
    assert!(!back.is_unread("k5099", base + chrono::Duration::seconds(5099)));
    // The oldest were dropped, so they read as new.
    assert!(back.is_unread("k0", base));
}
