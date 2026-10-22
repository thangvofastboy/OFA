use crate::orchestrator::peer_review::*;
use core::prelude::v1::test;

#[test]
fn peer_review_lifecycle_and_iteration_bounds() {
    let mut session = PeerReviewSession::new("coder-agent", "qa-agent", "Add authentication layer");
    assert_eq!(session.status, ReviewStatus::PendingReview);
    assert_eq!(session.iterations, 1);

    // First review requests changes with max 2 iterations
    let can_retry = session.review(false, "Missing unit tests for edge cases", 2);
    assert!(can_retry);
    assert_eq!(session.status, ReviewStatus::ChangesRequested);
    assert_eq!(session.iterations, 2);

    // Second review approves
    let can_retry_next = session.review(true, "Tests added, looks good!", 2);
    assert!(!can_retry_next);
    assert_eq!(session.status, ReviewStatus::Approved);
    assert_eq!(session.feedback_notes.len(), 2);
}
