//! What counts as a task's agent being there: an agent of the task's own
//! kind, whatever its status. A pane that shows no agent or another kind
//! reads as the agent having left. Its own kind with a status Herdr does not
//! know is there: a starting task is adopted after the grace, a running one
//! is not ended, and no notice goes to it. A pane id reused by another agent
//! never gets the task's notices or stop keys.
use super::watch::{ROOT, at, row};
use super::*;
use crate::tasks::watch::{Observed, RUNNING_GRACE, Step, Timers, Watcher};
use herdr_client::protocol::AgentStatus::{self, Idle, Unknown, Working};

/// This machine's default session, showing `kind` (`None`: no agent
/// detected) with `status` in pane `p2`.
fn pane_2(kind: Option<AgentKind>, status: AgentStatus) -> Observed {
    let mut observed = Observed::default();
    observed.connected(None, None, [("p2".to_owned(), kind, status)]);
    observed
}

#[test]
fn a_pane_without_the_tasks_own_agent_reads_as_left() {
    let open = [row(2, Some(1), TaskState::Running)];
    for (observed, what) in [
        (pane_2(None, Working), "no agent detected"),
        (
            pane_2(Some(AgentKind::Codex), Working),
            "another kind of agent",
        ),
    ] {
        let t0 = Instant::now();
        let mut timers = Timers::new();
        at(&open, ROOT, &observed, t0, &mut timers);
        let steps = at(&open, ROOT, &observed, t0 + RUNNING_GRACE, &mut timers);
        assert_eq!(steps, [Step::Unreported(2)], "{what}");
    }
    // Its own kind, working: it stays.
    let mut timers = Timers::new();
    let own = pane_2(Some(AgentKind::Claude), Working);
    let t0 = Instant::now();
    at(&open, ROOT, &own, t0, &mut timers);
    assert_eq!(
        at(&open, ROOT, &own, t0 + RUNNING_GRACE * 5, &mut timers),
        []
    );
}

#[test]
fn a_reused_pane_gets_no_stop_keys() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "lead")).unwrap();
    fixture.spawn("p2", kind("claude", "helper")).unwrap();
    // Task 3's agent left and a Codex agent now runs in its pane.
    pane_runs(&fixture, "p3", "codex");
    fixture
        .report(
            "p2",
            ReportRequest {
                cancel_children: true,
                ..done("enough")
            },
        )
        .unwrap();
    assert_eq!(state(&fixture, 3), TaskState::Cancelled);
    let calls = fixture.calls();
    assert!(calls.iter().any(|call| call == "agent get p3"), "{calls:?}");
    assert!(
        !calls
            .iter()
            .any(|call| call.starts_with("agent send-keys p3")),
        "{calls:?}"
    );
}

#[test]
fn a_pane_with_no_agent_left_gets_no_stop_keys() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "lead")).unwrap();
    fixture.spawn("p2", kind("claude", "helper")).unwrap();
    pane_runs(&fixture, "p3", "none");
    let failed = ReportRequest {
        status: ReportStatus::Failed,
        ..done("no")
    };
    fixture.report("p2", failed).unwrap();
    assert_eq!(state(&fixture, 3), TaskState::Cancelled);
    let calls = fixture.calls();
    assert!(
        !calls
            .iter()
            .any(|call| call.starts_with("agent send-keys p3")),
        "{calls:?}"
    );
}

#[test]
fn a_parent_whose_pane_runs_another_agent_gets_no_notice() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", role("design", "Design it")).unwrap();
    fixture.report("p2", done("designed")).unwrap();
    let mut other = Observed::default();
    other.connected(
        None,
        None,
        [("p1".to_owned(), Some(AgentKind::Codex), Idle)],
    );
    let mut watcher = Watcher::default();
    fixture.tick(&mut watcher, &other, Instant::now());
    assert_eq!(fixture.notices(), Vec::<String>::new());
    assert!(!fixture.task(2).notice_delivered, "still owed");
}

#[test]
fn its_own_agent_with_an_unknown_status_is_there() {
    let unknown = pane_2(Some(AgentKind::Claude), Unknown);
    let late = |t0: Instant| t0 + RUNNING_GRACE * 10;
    // A running task is not ended, as with its session not shown at all.
    for (observed, what) in [(&unknown, "unknown"), (&Observed::default(), "not shown")] {
        let open = [row(2, Some(1), TaskState::Running)];
        let t0 = Instant::now();
        let mut timers = Timers::new();
        at(&open, ROOT, observed, t0, &mut timers);
        assert_eq!(
            at(&open, ROOT, observed, late(t0), &mut timers),
            [],
            "{what}"
        );
        assert!(!timers.contains_key(&2), "{what}: no timer");
    }
    // A starting one is adopted after the grace: its agent is up.
    let open = [row(2, Some(1), TaskState::Starting)];
    let t0 = Instant::now();
    let mut timers = Timers::new();
    at(&open, ROOT, &unknown, t0, &mut timers);
    assert_eq!(
        at(&open, ROOT, &unknown, late(t0), &mut timers),
        [Step::Adopt(2)]
    );
    // An idle sighting's timer is dropped by one with an unknown status.
    let open = [row(2, Some(1), TaskState::Running)];
    let idle = pane_2(Some(AgentKind::Claude), Idle);
    let t0 = Instant::now();
    let mut timers = Timers::new();
    at(&open, ROOT, &idle, t0, &mut timers);
    at(&open, ROOT, &unknown, t0 + RUNNING_GRACE / 2, &mut timers);
    assert_eq!(at(&open, ROOT, &idle, t0 + RUNNING_GRACE, &mut timers), []);
}

#[test]
fn a_parent_with_an_unknown_status_gets_no_notice() {
    let parent = row(1, None, TaskState::Running);
    let mut unknown = Observed::default();
    unknown.connected(
        None,
        None,
        [("p1".to_owned(), Some(AgentKind::Claude), Unknown)],
    );
    assert_eq!(
        wake::delivery(Some(&parent), &unknown),
        wake::Delivery::Hold
    );
    let mut idle = Observed::default();
    idle.connected(
        None,
        None,
        [("p1".to_owned(), Some(AgentKind::Claude), Idle)],
    );
    assert_eq!(wake::delivery(Some(&parent), &idle), wake::Delivery::Send);
}
