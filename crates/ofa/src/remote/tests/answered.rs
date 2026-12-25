//! The fence on a phone's answers: a screen answered once, and the same
//! question for a short while after, whatever the revision.
use crate::remote::answered::{Answered, Seen};
use std::time::{Duration, Instant};

fn seen(revision: u64) -> Seen<'static> {
    Seen {
        boot: "boot",
        pane: "p3",
        revision,
    }
}

fn question(line: &str) -> Vec<String> {
    vec![
        "←  ☐ Color  ☐ Size  ✔ Submit  →".to_owned(),
        line.to_owned(),
    ]
}

#[test]
fn nothing_answered_refuses_nothing() {
    let none = Answered::default();
    assert!(!none.refuses(&seen(1), &question("Which color?"), Instant::now()));
}

#[test]
fn the_screen_an_answer_went_to_is_refused() {
    let at = Instant::now();
    let last = Answered::record(&seen(1), question("Which color?"), at);
    assert!(last.refuses(&seen(1), &question("Other?"), at + Duration::from_secs(60)));
}

#[test]
fn a_highlight_only_redraw_of_the_answered_question_is_refused() {
    let at = Instant::now();
    let last = Answered::record(&seen(1), question("Which color?"), at);
    // The highlight moved: a new revision, the same question.
    let later = at + Duration::from_millis(500);
    assert!(last.refuses(&seen(2), &question("Which color?"), later));
    // The next question is answered at once.
    assert!(!last.refuses(&seen(3), &question("How big?"), later));
}

#[test]
fn the_same_question_is_taken_again_after_a_while() {
    let at = Instant::now();
    let last = Answered::record(&seen(1), question("Which color?"), at);
    assert!(!last.refuses(
        &seen(2),
        &question("Which color?"),
        at + Duration::from_secs(6)
    ));
}

#[test]
fn another_pane_or_boot_is_not_fenced() {
    let at = Instant::now();
    let last = Answered::record(&seen(1), question("Which color?"), at);
    let other = Seen {
        boot: "boot",
        pane: "p4",
        revision: 1,
    };
    assert!(!last.refuses(&other, &question("Which color?"), at));
    let rebooted = Seen {
        boot: "boot2",
        pane: "p3",
        revision: 1,
    };
    assert!(!last.refuses(&rebooted, &question("Which color?"), at));
}
