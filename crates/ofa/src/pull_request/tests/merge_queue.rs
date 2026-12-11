use super::*;
use crate::{config::Theme, sidebar::row::PrBadge};

#[test]
fn parses_graphql_with_and_without_merge_queue_and_formats_badge() {
    let with_queue = serde_json::json!({
        "data": {
            "repository": {
                "mergeCommitAllowed": true,
                "squashMergeAllowed": true,
                "rebaseMergeAllowed": false,
                "pullRequests": {
                    "pageInfo": { "hasNextPage": false },
                    "nodes": [{
                        "number": 19,
                        "url": "https://github.com/example/project/pull/19",
                        "title": "Queued PR",
                        "state": "OPEN",
                        "isDraft": false,
                        "headRefName": "feature",
                        "headRefOid": "0123456789abcdef0123456789abcdef01234567",
                        "baseRefName": "main",
                        "additions": 10,
                        "deletions": 2,
                        "changedFiles": 1,
                        "updatedAt": "2026-10-01T00:00:00Z",
                        "mergeStateStatus": "CLEAN",
                        "reviewDecision": "APPROVED",
                        "isCrossRepository": false,
                        "headRepositoryOwner": { "login": "example" },
                        "headRepository": { "name": "project" },
                        "isInMergeQueue": true,
                        "mergeQueueEntry": { "position": 3 },
                        "mergeQueue": { "id": "MQ_123" },
                        "commits": { "nodes": [{ "commit": { "statusCheckRollup": {
                            "contexts": { "pageInfo": { "hasNextPage": false }, "nodes": [] }
                        } } }] }
                    }]
                }
            }
        }
    });

    let pr = parse_graphql(with_queue, "example", "project", "feature", None)
        .unwrap()
        .unwrap();
    assert!(pr.is_in_merge_queue);
    assert_eq!(pr.merge_queue_position, Some(3));
    assert!(pr.has_merge_queue);
    assert_eq!(pr.queued_label().as_deref(), Some("queued #3"));

    let badge = PrBadge::new(&pr, &Theme::default());
    assert_eq!(badge.number, "#19 queued #3");

    // Older JSON shape without merge queue fields still loads cleanly.
    let legacy = parse(&response().to_string(), "example", "project", "feature")
        .unwrap()
        .unwrap();
    assert!(!legacy.is_in_merge_queue);
    assert_eq!(legacy.merge_queue_position, None);
    assert!(!legacy.has_merge_queue);
    assert_eq!(legacy.queued_label(), None);
}
