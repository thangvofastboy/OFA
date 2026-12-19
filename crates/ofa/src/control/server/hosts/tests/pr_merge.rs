use super::super::pr::refusal;
use crate::{
    menu::PrChange,
    pull_request::{MergeMethod, QueueEntry, State, fixture},
};

#[test]
fn a_merge_or_queue_entry_is_refused_before_any_dialog_opens() {
    let open = fixture().unwrap();
    assert_eq!(refusal(&open, PrChange::Merge(None)), None);
    assert_eq!(
        refusal(&open, PrChange::Merge(Some(MergeMethod::Squash))),
        None
    );
    assert_eq!(
        refusal(&open, PrChange::Queue).as_deref(),
        Some("not queued: the base branch has no merge queue")
    );
    let mut closed = fixture().unwrap();
    closed.state = State::Closed;
    assert_eq!(
        refusal(&closed, PrChange::Merge(None)).as_deref(),
        Some("#8 is not open")
    );
    let mut draft = fixture().unwrap();
    draft.is_draft = true;
    assert!(
        refusal(&draft, PrChange::Queue)
            .unwrap()
            .contains("is a draft")
    );
    let mut squash_only = fixture().unwrap();
    squash_only.merge_methods = vec![MergeMethod::Squash];
    assert!(refusal(&squash_only, PrChange::Merge(Some(MergeMethod::Rebase))).is_some());
    squash_only.merge_methods.clear();
    assert_eq!(
        refusal(&squash_only, PrChange::Merge(None)).as_deref(),
        Some("The repository allows no merge method")
    );
}

#[test]
fn a_queued_pull_request_is_neither_merged_directly_nor_queued_again() {
    let mut pr = fixture().unwrap();
    pr.merge_queue = true;
    assert_eq!(refusal(&pr, PrChange::Queue), None);
    pr.queue = Some(QueueEntry { position: 2 });
    assert_eq!(
        refusal(&pr, PrChange::Queue).as_deref(),
        Some("#8 is already in the merge queue")
    );
    assert_eq!(
        refusal(&pr, PrChange::Merge(None)).as_deref(),
        Some("#8 is in the merge queue, which merges it")
    );
}
