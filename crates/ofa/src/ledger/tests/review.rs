use super::*;
use crate::ledger::review::{Error, transition};

#[test]
fn every_state_and_event_pair_follows_the_documented_flow() {
    use ReviewEvent as E;
    use ReviewState as S;
    let allowed = [
        (S::Running, E::RequestReview, S::NeedsReview),
        (S::NeedsReview, E::RequestChanges, S::ChangesRequested),
        (S::ChangesRequested, E::RequestReview, S::NeedsReview),
        (S::NeedsReview, E::Approve, S::Approved),
        (S::Approved, E::Merge, S::Merged),
    ];
    for &from in ReviewState::ALL {
        for &event in ReviewEvent::ALL {
            let expected = allowed
                .iter()
                .find(|(state, on, _)| *state == from && *on == event)
                .map(|(_, _, to)| *to);
            match expected {
                Some(to) => assert_eq!(transition(from, event), Ok(to), "{from} {event}"),
                None => assert_eq!(
                    transition(from, event),
                    Err(Error::Transition { from, event }),
                    "{from} {event}"
                ),
            }
        }
    }
}

#[test]
fn a_merged_run_takes_no_further_event() {
    for &event in ReviewEvent::ALL {
        assert!(transition(ReviewState::Merged, event).is_err());
    }
}

#[test]
fn stored_names_round_trip_and_are_unique() {
    let mut names = std::collections::HashSet::new();
    for &state in ReviewState::ALL {
        assert!(names.insert(state.as_str()));
        assert_eq!(ReviewState::parse(state.as_str()), Some(state));
    }
    assert_eq!(ReviewState::parse("Running"), None);
    assert_eq!(ReviewState::default(), ReviewState::Running);
}

#[test]
fn entries_carry_the_review_events_their_kinds_imply() {
    let none = serde_json::json!({});
    assert_eq!(
        ReviewEvent::of(TimelineKind::Merged, &none),
        Some(ReviewEvent::Merge)
    );
    assert_eq!(
        ReviewEvent::of(TimelineKind::ReviewNote, &none),
        Some(ReviewEvent::RequestChanges)
    );
    for (verdict, event) in [
        ("approve", Some(ReviewEvent::Approve)),
        ("changes", Some(ReviewEvent::RequestChanges)),
        ("review", Some(ReviewEvent::RequestReview)),
        ("maybe", None),
    ] {
        let payload = serde_json::json!({ "verdict": verdict });
        assert_eq!(
            ReviewEvent::of(TimelineKind::ReviewVerdict, &payload),
            event
        );
    }
    assert_eq!(ReviewEvent::of(TimelineKind::ReviewVerdict, &none), None);
    assert_eq!(ReviewEvent::of(TimelineKind::Dispatched, &none), None);
}

#[test]
fn a_refused_transition_explains_itself_through_the_ledger_error() {
    let error: crate::ledger::Error = transition(ReviewState::Running, ReviewEvent::Merge)
        .unwrap_err()
        .into();
    assert!(matches!(
        error,
        crate::ledger::Error::Review(Error::Transition {
            from: ReviewState::Running,
            event: ReviewEvent::Merge
        })
    ));
    assert_eq!(
        error.to_string(),
        "A run whose review is running cannot merge"
    );
}
