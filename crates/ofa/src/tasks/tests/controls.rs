//! The user's controls over a root's tree: pause and resume, and editing
//! its limits against a concurrent edit.
use super::*;
use crate::ledger::Reason;
use chrono::Utc;

#[test]
fn a_paused_tree_queues_new_sub_tasks_until_it_is_resumed() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.with(|env| pause(env, 1)).unwrap();
    assert!(fixture.store().is_paused(1).unwrap());
    let before = creates(&fixture.calls()).len();

    let spawned = fixture.spawn("p1", kind("claude", "a")).unwrap();

    assert_eq!(spawned.state, TaskState::Queued);
    assert_eq!(spawned.reason, Some(Reason::Paused));
    assert_eq!(creates(&fixture.calls()).len(), before);
    assert!(!fixture.store().promote_queued(2, Utc::now()).unwrap());

    fixture.with(|env| resume(env, 1)).unwrap();

    assert!(!fixture.store().is_paused(1).unwrap());
    assert_eq!(fixture.task(2).reason, None);
    assert!(fixture.store().promote_queued(2, Utc::now()).unwrap());
    let timeline = fixture.timeline(1);
    assert!(timeline.contains(&TimelineKind::TaskPaused), "{timeline:?}");
    assert!(
        timeline.contains(&TimelineKind::TaskResumed),
        "{timeline:?}"
    );
}

#[test]
fn only_an_open_root_is_paused_or_has_its_limits_edited() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "a")).unwrap();
    let edit = |id| fixture.with(|env| edit_limits(env, id, &limits(3, 12, 2), &limits(4, 12, 2)));

    let child = fixture.with(|env| pause(env, 2)).unwrap_err();
    assert!(matches!(child, Error::NotRoot { id: 2 }), "{child:?}");
    let child = edit(2).unwrap_err();
    assert!(matches!(child, Error::NotRoot { id: 2 }), "{child:?}");
    let missing = fixture.with(|env| resume(env, 99)).unwrap_err();
    assert!(matches!(missing, Error::NotFound { id: 99 }), "{missing:?}");

    fixture.with(|env| cancel(env, 1)).unwrap();
    let ended = fixture.with(|env| pause(env, 1)).unwrap_err();
    assert!(matches!(ended, Error::NotOpen { id: 1 }), "{ended:?}");
    let ended = edit(1).unwrap_err();
    assert!(matches!(ended, Error::NotOpen { id: 1 }), "{ended:?}");
    assert_eq!(fixture.store().limits(1).unwrap(), Some(limits(3, 12, 2)));
    assert!(!fixture.timeline(1).contains(&TimelineKind::TaskPaused));
}

#[test]
fn limits_change_only_from_the_values_the_user_edited() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    let edit = |was: Limits, new: Limits| fixture.with(|env| edit_limits(env, 1, &was, &new));

    edit(limits(3, 12, 2), limits(5, 20, 3)).unwrap();
    assert_eq!(fixture.store().limits(1).unwrap(), Some(limits(5, 20, 3)));

    // The phone saved first: the dialog's values are stale.
    let stale = edit(limits(3, 12, 2), limits(1, 12, 2)).unwrap_err();
    assert!(matches!(stale, Error::LimitsChanged { id: 1 }), "{stale:?}");
    let zero = edit(limits(5, 20, 3), limits(5, 0, 3)).unwrap_err();
    assert!(
        matches!(zero, Error::ZeroLimit { limit: "max_total" }),
        "{zero:?}"
    );
    assert_eq!(fixture.store().limits(1).unwrap(), Some(limits(5, 20, 3)));
    let changed = fixture
        .timeline(1)
        .into_iter()
        .filter(|kind| *kind == TimelineKind::TaskLimitsChanged)
        .count();
    assert_eq!(changed, 1);
}
