//! The user cancelling a task: its open subtree ends with it, and only
//! panes still running their task's own agent get the stop keys.
use super::*;

fn ended(fixture: &Fixture, id: i64) -> usize {
    fixture
        .timeline(id)
        .iter()
        .filter(|kind| **kind == TimelineKind::TaskEnded)
        .count()
}

fn stopped(calls: &[String], pane: &str) -> bool {
    calls
        .iter()
        .any(|call| call.starts_with(&format!("agent send-keys {pane} ")))
}

#[test]
fn cancelling_a_task_ends_its_subtree_and_stops_only_its_own_agents() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "a")).unwrap();
    fixture.spawn("p2", kind("claude", "b")).unwrap();
    let mut queued = kind("claude", "c");
    queued.after = Some(3);
    fixture.spawn("p2", queued).unwrap();
    assert_eq!(state(&fixture, 4), TaskState::Queued);
    // Task 3's agent left and another Claude agent now runs in its pane.
    std::fs::write(fixture.home.join("term.p3"), "term_other").unwrap();

    let cancelled = fixture.with(|env| cancel(env, 2)).unwrap();

    assert_eq!(cancelled.id, 2);
    assert_eq!(cancelled.state, TaskState::Cancelled);
    assert_eq!(cancelled.cancelled, vec![3, 4]);
    for id in [2, 3, 4] {
        assert_eq!(state(&fixture, id), TaskState::Cancelled, "task {id}");
    }
    assert_eq!(state(&fixture, 1), TaskState::Running);
    let calls = fixture.calls();
    assert!(
        calls.contains(&"agent send-keys p2 esc".to_owned()),
        "{calls:?}"
    );
    assert!(
        calls.contains(&"agent send-keys p2 ctrl+c".to_owned()),
        "{calls:?}"
    );
    assert!(calls.contains(&"agent get p3".to_owned()), "{calls:?}");
    assert!(!stopped(&calls, "p3"), "{calls:?}");
    assert!(!stopped(&calls, "p1"), "{calls:?}");
    // Exactly one entry, written by the cancel; the descendants' notices
    // are the watcher's to deliver.
    assert_eq!(ended(&fixture, 2), 1);
    assert!(!fixture.task(3).notice_delivered);
    assert!(!fixture.task(4).notice_delivered);
}

#[test]
fn a_pane_running_another_kind_of_agent_gets_no_stop_keys() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "a")).unwrap();
    pane_runs(&fixture, "p2", "codex");
    let cancelled = fixture.with(|env| cancel(env, 2)).unwrap();
    assert!(cancelled.cancelled.is_empty());
    assert_eq!(state(&fixture, 2), TaskState::Cancelled);
    let calls = fixture.calls();
    assert!(calls.contains(&"agent get p2".to_owned()), "{calls:?}");
    assert!(!stopped(&calls, "p2"), "{calls:?}");
}

#[test]
fn a_task_no_longer_open_is_refused_and_left_as_it_is() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "a")).unwrap();
    fixture.spawn("p1", kind("claude", "b")).unwrap();
    fixture.report("p2", done("a")).unwrap();
    let before = fixture.calls().len();

    let refused = fixture.with(|env| cancel(env, 2)).unwrap_err();
    assert!(matches!(refused, Error::NotOpen { id: 2 }), "{refused:?}");
    assert_eq!(state(&fixture, 2), TaskState::Done);
    assert_eq!(ended(&fixture, 2), 0);

    // A second cancel of a cancelled task changes nothing either.
    fixture.with(|env| cancel(env, 3)).unwrap();
    let after_first = fixture.calls().len();
    assert!(after_first > before);
    let refused = fixture.with(|env| cancel(env, 3)).unwrap_err();
    assert!(matches!(refused, Error::NotOpen { id: 3 }), "{refused:?}");
    assert_eq!(fixture.calls().len(), after_first);
    assert_eq!(ended(&fixture, 3), 1);

    let missing = fixture.with(|env| cancel(env, 99)).unwrap_err();
    assert!(matches!(missing, Error::NotFound { id: 99 }), "{missing:?}");
}
