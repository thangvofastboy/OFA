use super::*;

/// `actions` with `action` started and its request taken by a worker whose
/// reply is `completion`.
fn finish(actions: &mut Actions, action: Action, completion: crate::Result<Outcome>) {
    actions
        .start(action, &[MergeMethod::Squash], token(), gate())
        .unwrap();
    actions.waiting = None;
    actions.busy = true;
    let (requests, _) = mpsc::sync_channel(1);
    let (replies, results) = mpsc::sync_channel(1);
    replies
        .send((0, target(), Completion::Action(completion)))
        .unwrap();
    actions.worker = Some(Worker { requests, results });
    assert!(actions.poll());
}

fn outcome() -> Outcome {
    Outcome {
        message: "done".into(),
        url: None,
    }
}

#[test]
fn a_successful_merge_is_handed_over_once() {
    let mut actions = tracked();
    finish(
        &mut actions,
        Action::Merge(MergeMethod::Squash),
        Ok(outcome()),
    );
    assert_eq!(actions.take_merged(), Some(target()));
    assert_eq!(actions.take_merged(), None);
}

#[test]
fn comments_and_failed_merges_are_not_merges() {
    let mut actions = tracked();
    finish(&mut actions, Action::Comment("hi".into()), Ok(outcome()));
    assert_eq!(actions.take_merged(), None);
    finish(
        &mut actions,
        Action::Merge(MergeMethod::Squash),
        Err(Error::PrActionWorker),
    );
    assert_eq!(actions.take_merged(), None);
}
