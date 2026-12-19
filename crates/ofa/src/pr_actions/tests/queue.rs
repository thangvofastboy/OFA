use super::*;
use crate::pr_actions::queue::{self, enqueued, merge_refusal, queue_refusal};

#[test]
fn queueing_sends_one_mutation_naming_the_seen_head_and_is_not_retried() {
    let target = target();
    let mut sent = Vec::new();
    let result = perform(
        &target,
        &grant(Intent::Merge),
        Action::Queue,
        |context, query, variables| {
            sent.push((context, query.to_owned(), variables));
            Err(Error::GitHubRejected("Head branch was modified".into()))
        },
    );
    assert!(matches!(result, Err(Error::GitHubRejected(_))));
    assert_eq!(sent.len(), 1, "a refused entry is never sent again");
    let (context, query, variables) = &sent[0];
    assert_eq!(*context, "pr_enqueue");
    assert!(query.contains("enqueuePullRequest") && query.contains("expectedHeadOid"));
    assert_eq!(
        variables,
        &json!({"id": "PR_kwDOfixture8", "head": "0123456789abcdef0123456789abcdef01234567"})
    );
}

#[test]
fn queueing_needs_the_merge_grant() {
    let mut sends = 0;
    let result = perform(
        &target(),
        &grant(Intent::Comment),
        Action::Queue,
        |_, _, _| {
            sends += 1;
            Ok(json!({}))
        },
    );
    assert!(result.is_err());
    assert_eq!(sends, 0);
}

#[test]
fn an_entry_reply_must_name_the_same_pull_request() {
    let target = target();
    let reply = |url: &str, position: Value| json!({"data": {"enqueuePullRequest": {"mergeQueueEntry": {"position": position, "pullRequest": {"url": url}}}}});
    let added = enqueued(&reply(&target.url, json!(2)), &target).unwrap();
    assert_eq!(added.message, "Added #8 to the merge queue at position 2");
    assert_eq!(added.url.as_deref(), Some(target.url.as_str()));
    let unplaced = enqueued(&reply(&target.url, json!(null)), &target).unwrap();
    assert_eq!(unplaced.message, "Added #8 to the merge queue");
    assert!(matches!(
        enqueued(
            &reply("https://github.com/example/project/pull/9", json!(1)),
            &target
        ),
        Err(Error::PrIdentity)
    ));
    assert!(matches!(
        enqueued(
            &json!({"data": {"enqueuePullRequest": {"mergeQueueEntry": null}}}),
            &target
        ),
        Err(Error::PrIdentity)
    ));
}

#[test]
fn a_queue_entry_is_validated_and_queued_like_a_merge() {
    let mut actions = tracked();
    actions.start(Action::Queue, &[], token(), gate()).unwrap();
    assert_eq!(actions.running(), Some(&Action::Queue));
    assert!(matches!(
        actions.start(Action::Queue, &[], token(), gate()),
        Err(Error::PrActionBusy)
    ));
}

#[test]
fn only_a_base_branch_with_a_queue_takes_an_entry_and_only_once() {
    let mut pr = fixture().unwrap();
    assert!(matches!(queue_refusal(&pr), Err(queue::Error::NoQueue)));
    assert_eq!(
        queue_refusal(&pr).unwrap_err().to_string(),
        "not queued: the base branch has no merge queue"
    );
    pr.merge_queue = true;
    assert!(queue_refusal(&pr).is_ok());
    assert!(merge_refusal(&pr).is_ok());
    pr.queue = Some(crate::pull_request::QueueEntry { position: 1 });
    assert!(matches!(
        queue_refusal(&pr),
        Err(queue::Error::Queued { number: 8 })
    ));
    // A queued pull request merges through the queue, not directly.
    assert!(matches!(
        merge_refusal(&pr),
        Err(queue::Error::InQueue { number: 8 })
    ));
}
