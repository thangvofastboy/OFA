use super::stack::pull_request;
use serde_json::json;

#[test]
fn a_queued_pull_request_reads_its_place_and_the_badge_says_so() {
    let pr = pull_request(json!({
        "isMergeQueueEnabled": true,
        "mergeQueueEntry": {"position": 3}
    }));
    assert!(pr.merge_queue);
    assert_eq!(pr.queue.map(|entry| entry.position), Some(3));
    assert_eq!(pr.badge_note().as_deref(), Some("queued 3"));
    // GitHub may leave the place out; the entry still says queued.
    let pr = pull_request(json!({"mergeQueueEntry": {"position": null}}));
    assert_eq!(pr.badge_note().as_deref(), Some("queued"));
}

#[test]
fn queue_fields_are_optional_and_never_fail_the_lookup() {
    // The shape an older query, or a repository without a queue, answers.
    let pr = pull_request(json!({}));
    assert!(!pr.merge_queue);
    assert_eq!(pr.queue, None);
    assert_eq!(pr.badge_note(), None);
    for (enabled, entry) in [
        (json!(null), json!(null)),
        (json!("yes"), json!("first")),
        (json!(1), json!(true)),
    ] {
        let pr = pull_request(json!({"isMergeQueueEnabled": enabled, "mergeQueueEntry": entry}));
        assert_eq!(pr.number, 8);
        assert!(!pr.merge_queue);
        assert_eq!(pr.queue, None);
    }
}

#[test]
fn every_lookup_asks_for_the_queue() {
    for fields in [
        super::super::fetch::fields(),
        super::super::fetch::STACKED_FIELDS,
    ] {
        assert!(fields.contains("isMergeQueueEnabled mergeQueueEntry { position }"));
    }
}
