use super::*;
use usage::from_state;

#[test]
fn usage_comes_from_the_newest_entry_of_a_profile_in_either_key_order() {
    let old = json!({"limits": [["5 giờ", 91, "d"], ["7 ngày", 65, "d"]], "at": 1_000.0});
    let new = json!({"limits": [["5 giờ", 3, "d"], ["7 ngày", 42, "d"]], "at": 2_000.0});
    for cache in [
        json!({"p|old@x": old, "p|new@x": new}),
        json!({"p|new@x": new, "p|old@x": old}),
    ] {
        let p = from_state("p".into(), None, Some(&cache));
        assert_eq!(
            (p.five_hour, p.seven_day, p.email.as_deref()),
            (Some(3.), Some(42.), Some("new@x"))
        );
    }
}

#[test]
fn a_later_failed_check_wins_over_an_older_read_so_its_note_shows() {
    let cache = json!({
        "p|old@x": {"limits": [["5 giờ", 80, "d"]], "at": 1_000.0},
        "p|new@x": {"checked": 2_000.0, "note": "403"},
    });
    let p = from_state("p".into(), None, Some(&cache));
    assert_eq!(
        (p.five_hour, p.note.as_deref(), p.email.as_deref()),
        (None, Some("403"), Some("new@x"))
    );
}
