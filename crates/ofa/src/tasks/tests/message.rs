//! The user's message to a running task's agent: one clean, bounded line,
//! typed only into a pane that still runs the task's own agent.
use super::*;
use crate::ledger::ReasonChange;
use chrono::Utc;

/// A root in `p1` with a running sub-task 2 in `p2`.
fn running() -> Fixture {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "a")).unwrap();
    fixture
}

fn send(fixture: &Fixture, id: i64, text: &str) -> Result<()> {
    fixture.with(|env| message(env, id, text))
}

/// The prompts typed since call `from`.
fn prompts_since(fixture: &Fixture, from: usize) -> Vec<String> {
    fixture.calls()[from..]
        .iter()
        .filter(|call| call.starts_with("agent prompt "))
        .cloned()
        .collect()
}

#[test]
fn a_message_reaches_a_running_agent_as_one_clean_line() {
    let fixture = running();
    let before = fixture.calls().len();

    send(
        &fixture,
        2,
        "  fix the\ttests\r\nthen\u{2028}report \u{1b}[31mnow\u{202e} ",
    )
    .unwrap();

    assert_eq!(
        prompts_since(&fixture, before),
        ["agent prompt p2 fix the tests  then report [31mnow"]
    );
    assert!(
        fixture.calls()[before..].contains(&"agent get p2".to_owned()),
        "{:?}",
        fixture.calls()
    );
    assert!(fixture.timeline(2).contains(&TimelineKind::Prompted));
}

#[test]
fn an_empty_or_overlong_message_is_refused_before_anything_is_sent() {
    let fixture = running();
    let before = fixture.calls().len();

    let empty = send(&fixture, 2, " \n\t\u{1b} ").unwrap_err();
    assert!(matches!(empty, Error::MessageEmpty), "{empty:?}");
    let long = send(&fixture, 2, &"a".repeat(4097)).unwrap_err();
    assert!(
        matches!(long, Error::MessageTooLong { max: 4096 }),
        "{long:?}"
    );
    assert_eq!(fixture.calls().len(), before);

    // The bound counts characters after trimming.
    send(&fixture, 2, &format!("  {}  ", "é".repeat(4096))).unwrap();
    assert_eq!(prompts_since(&fixture, before).len(), 1);
}

#[test]
fn only_a_running_task_with_a_pane_gets_a_message() {
    let fixture = running();
    let mut queued = kind("claude", "b");
    queued.after = Some(2);
    fixture.spawn("p1", queued).unwrap();
    assert!(
        fixture
            .store()
            .transition(
                2,
                &[TaskState::Running],
                TaskState::Starting,
                ReasonChange::Keep,
                Utc::now(),
            )
            .unwrap()
    );
    let before = fixture.calls().len();

    let starting = send(&fixture, 2, "hi").unwrap_err();
    assert!(matches!(starting, Error::NotOpen { id: 2 }), "{starting:?}");
    let queued = send(&fixture, 3, "hi").unwrap_err();
    assert!(matches!(queued, Error::NotOpen { id: 3 }), "{queued:?}");
    let missing = send(&fixture, 99, "hi").unwrap_err();
    assert!(matches!(missing, Error::NotFound { id: 99 }), "{missing:?}");
    assert_eq!(fixture.calls().len(), before);
}

#[test]
fn a_pane_no_longer_running_the_tasks_agent_gets_no_message() {
    let fixture = running();
    // Another Claude agent now runs in task 2's pane.
    std::fs::write(fixture.home.join("term.p2"), "term_other").unwrap();
    let before = fixture.calls().len();
    let reused = send(&fixture, 2, "hi").unwrap_err();
    assert!(matches!(reused, Error::NotOwnAgent { id: 2 }), "{reused:?}");

    pane_runs(&fixture, "p2", "none");
    let gone = send(&fixture, 2, "hi").unwrap_err();
    assert!(matches!(gone, Error::NotOwnAgent { id: 2 }), "{gone:?}");

    assert!(prompts_since(&fixture, before).is_empty());
    assert!(!fixture.timeline(2).contains(&TimelineKind::Prompted));
}

#[test]
fn a_pane_that_cannot_be_read_gets_no_message() {
    let fixture = Fixture::new("agent get");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "a")).unwrap();
    let before = fixture.calls().len();

    let failed = send(&fixture, 2, "hi").unwrap_err();

    assert!(matches!(failed, Error::Script { .. }), "{failed:?}");
    assert!(prompts_since(&fixture, before).is_empty());
}
