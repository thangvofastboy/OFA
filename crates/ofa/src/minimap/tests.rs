#![allow(clippy::unwrap_used)]

use super::*;

fn range(row: u32) -> TextRange {
    TextRange {
        start: TextPoint { row, col: 2 },
        end: TextPoint { row, col: 6 },
    }
}

fn found(pane: &str, matches: Option<TextRange>) -> ScrollbackResponse {
    ScrollbackResponse::PaneCopySearch(CopySearchResult {
        pane_id: pane.to_owned(),
        content_revision: 7,
        matches: matches.into_iter().collect(),
        total: 0,
        current: matches.map(|_| 0),
        current_global: None,
    })
}

/// Sends the scan's due request and answers it with `answer`.
fn step(scan: &mut Scan, answer: ScrollbackResponse) {
    scan.request().unwrap();
    scan.sent("req".to_owned());
    assert!(scan.answer("req", Ok(answer)));
}

#[test]
fn a_scan_finds_each_error_row_in_order_and_then_wraps() {
    let mut scan = Scan::default();
    scan.start("boot", "p1", 7);
    let first = scan.request().unwrap();
    assert_eq!(first.cursor, TextPoint::default());
    assert_eq!(first.content_revision, 7);
    assert!(first.previous.is_none());

    step(&mut scan, found("p1", Some(range(3))));
    assert_eq!(scan.request().unwrap().previous, Some(range(3)));
    // A second error later on the same row: one row mark, two matches.
    let later = TextRange {
        start: TextPoint { row: 3, col: 20 },
        end: TextPoint { row: 3, col: 24 },
    };
    step(&mut scan, found("p1", Some(later)));
    step(&mut scan, found("p1", Some(range(9))));
    step(&mut scan, found("p1", Some(range(4)))); // wrapped to the top
    assert_eq!(scan.rows(), [3, 9]);
    assert_eq!(scan.phase(), &Phase::Done(Stop::Finished));
    assert!(scan.request().is_none());
}

#[test]
fn a_scan_with_no_match_is_finished_and_empty() {
    let mut scan = Scan::default();
    scan.start("boot", "p1", 7);
    step(&mut scan, found("p1", None));
    assert!(scan.rows().is_empty());
    assert_eq!(scan.phase(), &Phase::Done(Stop::Finished));
}

#[test]
fn a_scan_stops_at_the_cap_and_says_so() {
    let mut scan = Scan::default();
    scan.start("boot", "p1", 7);
    for row in 0..CAP as u32 {
        step(&mut scan, found("p1", Some(range(row * 2))));
    }
    assert_eq!(scan.rows().len(), CAP);
    assert_eq!(scan.phase(), &Phase::Done(Stop::Capped));
    assert!(scan.request().is_none());
}

#[test]
fn a_failed_answer_ends_the_scan_with_its_reason() {
    let mut scan = Scan::default();
    scan.start("boot", "p1", 7);
    scan.sent("req".to_owned());
    assert!(scan.answer("req", Err(Error::Disconnected)));
    assert!(matches!(scan.phase(), Phase::Done(Stop::Failed(text)) if !text.is_empty()));
}

#[test]
fn a_full_queue_is_retried_and_other_send_errors_end_the_scan() {
    let mut scan = Scan::default();
    scan.start("boot", "p1", 7);
    scan.send_failed(&Error::Full);
    assert_eq!(scan.phase(), &Phase::Scanning);
    scan.send_failed(&Error::Disconnected);
    assert!(matches!(scan.phase(), Phase::Done(Stop::Failed(_))));
}

#[test]
fn answers_for_other_requests_or_panes_are_not_taken() {
    let mut scan = Scan::default();
    scan.start("boot", "p1", 7);
    scan.sent("req".to_owned());
    assert!(!scan.answer("other", Ok(found("p1", Some(range(1))))));
    // Another pane's answer is taken but adds nothing.
    assert!(scan.answer("req", Ok(found("p2", Some(range(1))))));
    assert!(scan.rows().is_empty());
}

#[test]
fn fractions_are_clamped_and_empty_history_is_the_top() {
    assert_eq!(fraction(50, 100), 0.5);
    assert_eq!(fraction(200, 100), 1.0);
    assert_eq!(fraction(5, 0), 0.0);
}

#[test]
fn clearing_forgets_the_pane() {
    let mut scan = Scan::default();
    scan.start("boot", "p1", 7);
    scan.clear();
    assert_eq!(scan.pane_id(), "");
    assert_eq!(scan.phase(), &Phase::Idle);
}
