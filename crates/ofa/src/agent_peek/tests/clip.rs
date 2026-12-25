use crate::agent_peek::clip::{MAX_BYTES, MAX_ROWS, clip};

fn rows(text: &str) -> Vec<String> {
    clip(text).rows
}

#[test]
fn padding_blank_rows_and_control_characters_go() {
    assert_eq!(
        rows("\n  a  \r\n   \n\u{1b}[31mb\u{7}\u{9d}\tc\n\n"),
        ["  a", "[31mb c"]
    );
    assert!(rows("").is_empty());
}

#[test]
fn only_the_last_rows_are_kept() {
    let text: String = (0..40).map(|i| format!("row {i}\n")).collect();
    let kept = rows(&text);
    assert_eq!(kept.len(), MAX_ROWS);
    assert_eq!(
        (kept[0].as_str(), kept[MAX_ROWS - 1].as_str()),
        ("row 24", "row 39")
    );
}

#[test]
fn the_oldest_rows_give_way_to_the_byte_bound() {
    let long = "x".repeat(MAX_BYTES / 2);
    let kept = rows(&format!("old\n{long}\n{long}\n"));
    assert_eq!(kept, [long.clone(), long]);
}

#[test]
fn one_long_row_is_cut_between_characters() {
    // Three bytes each, so the bound falls inside one.
    let kept = rows(&"\u{20ac}".repeat(MAX_BYTES));
    assert_eq!(kept, ["\u{20ac}".repeat(MAX_BYTES / 3)]);
}

#[test]
fn a_trailing_input_box_goes_with_its_hints() {
    for input in [
        "╭──────────╮\n│ > draft  │\n╰──────────╯\n  ? for shortcuts",
        "──────────\n❯\u{a0}\n──────────\n  ⏵⏵ auto mode on",
        "────── label ──\n> one\n  two\n──────────",
    ] {
        assert_eq!(rows(&format!("done\n{input}\n")), ["done"], "{input}");
    }
}

#[test]
fn a_box_that_asks_something_stays() {
    for text in [
        "╭───────╮\n│ Allow?│\n│ ❯ 1. Yes │\n╰───────╯",
        "──────────\n❯ 1. Yes\n  2. No\n──────────",
        "┌─────┐\n│ a │ b │\n└─────┘",
        "$ make\n────────\nok",
    ] {
        assert_eq!(rows(text), text.lines().collect::<Vec<_>>(), "{text}");
    }
}

#[test]
fn a_box_far_above_the_end_stays() {
    let text = "──────\n> x\n──────\na\nb\nc\nd";
    assert_eq!(rows(text).len(), 7);
}

#[test]
fn the_revision_follows_the_rows_only() {
    let first = clip("a\nb\n");
    assert_eq!(first.rev, clip("\na   \n\nb").rev);
    assert_ne!(first.rev, clip("a\nc\n").rev);
    assert_ne!(first.rev, clip("ab\n").rev);
}
