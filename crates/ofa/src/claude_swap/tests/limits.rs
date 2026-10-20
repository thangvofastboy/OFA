use super::super::usage::from_state;
use serde_json::json;
use std::time::{Duration, SystemTime};

#[test]
fn every_window_the_cache_has_is_kept_in_order() {
    let cache = json!({"p|e": {"limits": [
        ["5 giờ", 67, "d"], ["7 ngày", 0, "d"], ["7 ngày Fable", 12.5, "d"]
    ]}});
    let p = from_state("p".into(), None, Some(&cache));
    assert_eq!(
        p.limits,
        [
            ("5 giờ".to_owned(), 67.),
            ("7 ngày".to_owned(), 0.),
            ("7 ngày Fable".to_owned(), 12.5)
        ]
    );
}

#[test]
fn rows_that_are_not_a_label_and_a_number_are_skipped() {
    let cache = json!({"p|e": {"limits": [["5 giờ", "x"], [1, 2], ["7 ngày", 150], "junk"]}});
    let p = from_state("p".into(), None, Some(&cache));
    assert_eq!(p.limits, [("7 ngày".to_owned(), 100.)]);
}

#[test]
fn the_read_time_comes_from_the_epoch_seconds_and_a_bad_one_is_dropped() {
    let cache = json!({"a|e": {"limits": [], "at": 1000.5}, "b|e": {"limits": [], "at": -3}});
    let a = from_state("a".into(), None, Some(&cache));
    assert_eq!(
        a.updated,
        Some(SystemTime::UNIX_EPOCH + Duration::from_secs_f64(1000.5))
    );
    assert_eq!(from_state("b".into(), None, Some(&cache)).updated, None);
}

#[test]
fn a_note_is_kept_but_bounded_and_a_blank_one_is_dropped() {
    let long = "x".repeat(500);
    let cache = json!({
        "a|e": {"limits": [], "note": "token đã hết hạn"},
        "b|e": {"limits": [], "note": long},
        "c|e": {"limits": [], "note": "   "},
    });
    assert_eq!(
        from_state("a".into(), None, Some(&cache)).note.as_deref(),
        Some("token đã hết hạn")
    );
    assert_eq!(
        from_state("b".into(), None, Some(&cache))
            .note
            .unwrap()
            .chars()
            .count(),
        200
    );
    assert_eq!(from_state("c".into(), None, Some(&cache)).note, None);
}
