//! The watcher's decisions, from fake rows and snapshots with explicit
//! `Instant`s: no ledger, no `herdr`.
use super::*;
use crate::tasks::watch::{Observed, RUNNING_GRACE, STARTING_GRACE, Step, Timers, plan};
use chrono::Utc;
use herdr_client::protocol::AgentStatus::{self, Blocked, Idle, Working};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Task `id` under `parent`, in `state`, its Claude agent in pane `p<id>`
/// of this machine's default session.
pub(super) fn row(id: i64, parent: Option<i64>, state: TaskState) -> Task {
    let now = Utc::now();
    Task {
        id,
        root_id: 1,
        parent_id: parent,
        repo: "/r".into(),
        title: String::new(),
        prompt: String::new(),
        role: None,
        kind: "claude".into(),
        model: None,
        effort: None,
        profile: None,
        launch_profile: None,
        state,
        after_id: None,
        retry_of: None,
        host: None,
        session: None,
        workspace: None,
        pane: Some(format!("p{id}")),
        terminal: Some(format!("term{id}")),
        agent_name: None,
        worktree: None,
        branch: None,
        base: None,
        report: None,
        report_status: None,
        reason: None,
        notice_delivered: false,
        depth: u32::from(parent.is_some()),
        created_at: now,
        started_at: None,
        updated_at: now,
    }
}

fn after(mut task: Task, id: i64) -> Task {
    task.after_id = Some(id);
    task
}

/// This machine's default session, running a Claude agent in each of
/// `agents`' panes.
pub(super) fn seen(agents: &[(&str, AgentStatus)]) -> Observed {
    let mut observed = Observed::default();
    observed.connected(
        None,
        None,
        agents
            .iter()
            .map(|(pane, status)| ((*pane).to_owned(), Some(AgentKind::Claude), *status)),
    );
    observed
}

/// The open rows' states, plus `extra` (tasks that ended).
fn known(open: &[Task], extra: &[(i64, TaskState)]) -> HashMap<i64, TaskState> {
    open.iter()
        .map(|task| (task.id, task.state))
        .chain(extra.iter().copied())
        .collect()
}

/// Root 1, running: the parent of the sub-tasks the tests watch.
pub(super) const ROOT: &[(i64, TaskState)] = &[(1, TaskState::Running)];

/// One plan at `at`, no task waiting on its sub-tasks, any gap between
/// plans counting as continuous sighting.
pub(super) fn at(
    open: &[Task],
    extra: &[(i64, TaskState)],
    observed: &Observed,
    at: Instant,
    timers: &mut Timers,
) -> Vec<Step> {
    plan(
        open,
        &known(open, extra),
        |_| false,
        observed,
        at,
        Duration::MAX,
        timers,
    )
}

#[test]
fn an_idle_running_task_ends_unreported_after_the_grace() {
    let open = [row(2, Some(1), TaskState::Running)];
    let observed = seen(&[("p2", Idle)]);
    let t0 = Instant::now();
    let mut timers = Timers::new();
    assert_eq!(at(&open, ROOT, &observed, t0, &mut timers), []);
    let early = t0 + RUNNING_GRACE - Duration::from_millis(1);
    assert_eq!(at(&open, ROOT, &observed, early, &mut timers), []);
    assert_eq!(
        at(&open, ROOT, &observed, t0 + RUNNING_GRACE, &mut timers),
        [Step::Unreported(2)]
    );
}

#[test]
fn work_in_between_starts_the_grace_again() {
    let open = [row(2, Some(1), TaskState::Running)];
    let t0 = Instant::now();
    let mut timers = Timers::new();
    at(&open, ROOT, &seen(&[("p2", Idle)]), t0, &mut timers);
    let half = t0 + RUNNING_GRACE / 2;
    for status in [Working, Blocked] {
        assert_eq!(
            at(&open, ROOT, &seen(&[("p2", status)]), half, &mut timers),
            []
        );
    }
    // Idle again from here: the grace counts from this sighting.
    let idle = seen(&[("p2", Idle)]);
    let again = t0 + RUNNING_GRACE;
    assert_eq!(at(&open, ROOT, &idle, again, &mut timers), []);
    let early = again + RUNNING_GRACE - Duration::from_millis(1);
    assert_eq!(at(&open, ROOT, &idle, early, &mut timers), []);
    assert_eq!(
        at(&open, ROOT, &idle, again + RUNNING_GRACE, &mut timers),
        [Step::Unreported(2)]
    );
}

#[test]
fn a_session_no_window_shows_decides_nothing() {
    let mut open = vec![
        row(1, None, TaskState::Running),
        row(2, Some(1), TaskState::Starting),
    ];
    open[1].host = Some("build-box".into());
    open[1].session = Some("default".into());
    // Connected to this machine only, where pane p2 runs nothing.
    let observed = seen(&[("p1", Working)]);
    let t0 = Instant::now();
    let mut timers = Timers::new();
    at(&open, &[], &observed, t0, &mut timers);
    let late = t0 + STARTING_GRACE * 10;
    assert_eq!(at(&open, &[], &observed, late, &mut timers), []);
    // With nothing connected at all, the root is not judged either.
    assert_eq!(at(&open, &[], &Observed::default(), late, &mut timers), []);
}

#[test]
fn a_supervisor_waiting_on_its_children_is_not_ended_but_a_gone_one_is() {
    // Task 2 supervises task 3 under root 1.
    let open = [
        row(2, Some(1), TaskState::Running),
        row(3, Some(2), TaskState::Running),
    ];
    let t0 = Instant::now();
    let late = t0 + RUNNING_GRACE * 3;
    let mut timers = Timers::new();
    let idle = seen(&[("p2", Idle), ("p3", Working)]);
    let parent = |id| id == 2;
    let tree = known(&open, ROOT);
    plan(&open, &tree, parent, &idle, t0, Duration::MAX, &mut timers);
    assert_eq!(
        plan(
            &open,
            &tree,
            parent,
            &idle,
            late,
            Duration::MAX,
            &mut timers
        ),
        [],
        "an open child"
    );
    // Its child ended and the notice is still owed: it waits for it.
    let alone = [row(2, Some(1), TaskState::Running)];
    let owed = |id| id == 2;
    let known = known(&alone, &[(1, TaskState::Running), (3, TaskState::Done)]);
    let only = seen(&[("p2", Idle)]);
    plan(
        &alone,
        &known,
        owed,
        &only,
        late,
        Duration::MAX,
        &mut timers,
    );
    let later = late + RUNNING_GRACE * 3;
    let steps = plan(
        &alone,
        &known,
        owed,
        &only,
        later,
        Duration::MAX,
        &mut timers,
    );
    assert_eq!(steps, [], "a notice owed");
    // Gone, though, it ends with its children.
    let gone = seen(&[("p3", Working)]);
    at(&open, ROOT, &gone, later, &mut timers);
    assert_eq!(
        at(&open, ROOT, &gone, later + RUNNING_GRACE, &mut timers),
        [Step::Unreported(2)]
    );
}

#[test]
fn a_root_is_never_ended_idle_or_gone() {
    let open = [row(1, None, TaskState::Running)];
    let t0 = Instant::now();
    let mut timers = Timers::new();
    let idle = seen(&[("p1", Idle)]);
    at(&open, &[], &idle, t0, &mut timers);
    assert_eq!(
        at(&open, &[], &idle, t0 + RUNNING_GRACE * 10, &mut timers),
        []
    );
    // Gone: the user sees "supervisor gone" and decides.
    let gone = seen(&[]);
    let later = t0 + RUNNING_GRACE * 20;
    at(&open, &[], &gone, later, &mut timers);
    assert_eq!(
        at(&open, &[], &gone, later + RUNNING_GRACE * 10, &mut timers),
        []
    );
}

#[test]
fn a_slow_start_does_not_count_towards_the_running_grace() {
    let mut task = row(2, Some(1), TaskState::Starting);
    let t0 = Instant::now();
    let mut timers = Timers::new();
    // The pane is recorded; Herdr has not shown the agent yet.
    at(&[task.clone()], ROOT, &seen(&[]), t0, &mut timers);
    task.state = TaskState::Running;
    let running = [task];
    // Its first prompt just went in, and the snapshot still says idle.
    let idle = seen(&[("p2", Idle)]);
    let started = t0 + RUNNING_GRACE * 2;
    assert_eq!(at(&running, ROOT, &idle, started, &mut timers), []);
    assert_eq!(
        at(&running, ROOT, &idle, started + RUNNING_GRACE, &mut timers),
        [Step::Unreported(2)]
    );
}

#[test]
fn a_starting_task_without_an_agent_fails_after_its_grace() {
    let mut unlaunched = row(2, Some(1), TaskState::Starting);
    unlaunched.pane = None;
    let open = [
        row(1, None, TaskState::Running),
        unlaunched,
        row(3, Some(1), TaskState::Starting),
    ];
    // Task 3's agent is up; task 2 never recorded a pane.
    let observed = seen(&[("p1", Working), ("p3", Working)]);
    let t0 = Instant::now();
    let mut timers = Timers::new();
    assert_eq!(at(&open, &[], &observed, t0, &mut timers), []);
    // A running task's grace is not a starting one's.
    assert_eq!(
        at(&open, &[], &observed, t0 + RUNNING_GRACE, &mut timers),
        []
    );
    assert_eq!(
        at(&open, &[], &observed, t0 + STARTING_GRACE, &mut timers),
        [Step::LaunchLost(2), Step::Adopt(3)]
    );
}

#[test]
fn queued_tasks_follow_their_after_task_and_promote_last_oldest_first() {
    let open = [
        row(1, None, TaskState::Running),
        after(row(5, Some(1), TaskState::Queued), 2),
        after(row(6, Some(1), TaskState::Queued), 3),
        after(row(7, Some(1), TaskState::Queued), 2),
        after(row(8, Some(1), TaskState::Queued), 4),
        after(row(9, Some(1), TaskState::Queued), 10),
        row(11, Some(1), TaskState::Running),
    ];
    let observed = seen(&[("p1", Working), ("p11", Working)]);
    let ended = [
        (2, TaskState::Done),
        (3, TaskState::Failed),
        (4, TaskState::Running),
    ];
    let mut timers = Timers::new();
    // 9 waits on a task the ledger no longer holds: it can never start.
    assert_eq!(
        at(&open, &ended, &observed, Instant::now(), &mut timers),
        [
            Step::DependencyFailed(6),
            Step::DependencyFailed(9),
            Step::Promote(5),
            Step::Promote(7),
        ]
    );
}

#[test]
fn every_dead_end_dependency_cancels() {
    for state in [
        TaskState::Failed,
        TaskState::Cancelled,
        TaskState::Denied,
        TaskState::FinishedUnreported,
    ] {
        let open = [
            row(1, None, TaskState::Running),
            after(row(3, Some(1), TaskState::Queued), 2),
        ];
        let observed = seen(&[("p1", Working)]);
        let steps = at(
            &open,
            &[(2, state)],
            &observed,
            Instant::now(),
            &mut Timers::new(),
        );
        assert_eq!(steps, [Step::DependencyFailed(3)], "{state}");
    }
}

#[test]
fn tasks_under_an_ended_parent_are_cancelled() {
    let open = [
        row(2, Some(1), TaskState::Queued),
        row(3, Some(1), TaskState::AwaitingApproval),
        row(4, Some(1), TaskState::Running),
    ];
    let observed = seen(&[("p4", Working)]);
    let steps = at(
        &open,
        &[(1, TaskState::Done)],
        &observed,
        Instant::now(),
        &mut Timers::new(),
    );
    assert_eq!(
        steps,
        [Step::Orphaned(2), Step::Orphaned(3), Step::Orphaned(4)]
    );
}

#[test]
fn a_new_watcher_gives_every_stopped_agent_a_fresh_grace() {
    let open = [row(2, Some(1), TaskState::Running)];
    let observed = seen(&[("p2", Idle)]);
    let t0 = Instant::now();
    let mut before = Timers::new();
    at(&open, ROOT, &observed, t0, &mut before);
    // The app restarts: its watcher starts without timers, long after the
    // agent went idle.
    let restart = t0 + RUNNING_GRACE * 5;
    let mut rebuilt = Timers::new();
    assert_eq!(at(&open, ROOT, &observed, restart, &mut rebuilt), []);
    let early = restart + RUNNING_GRACE - Duration::from_millis(1);
    assert_eq!(at(&open, ROOT, &observed, early, &mut rebuilt), []);
    assert_eq!(
        at(
            &open,
            ROOT,
            &observed,
            restart + RUNNING_GRACE,
            &mut rebuilt
        ),
        [Step::Unreported(2)]
    );
}

#[test]
fn timers_of_tasks_no_longer_open_are_dropped() {
    let open = [row(2, Some(1), TaskState::Running)];
    let mut timers = Timers::new();
    let t0 = Instant::now();
    at(&open, ROOT, &seen(&[("p2", Idle)]), t0, &mut timers);
    assert!(timers.contains_key(&2));
    at(&[], &[], &Observed::default(), t0, &mut timers);
    assert!(timers.is_empty());
}

#[test]
fn either_spelling_of_the_default_session_is_one_session() {
    let mut open = [row(2, Some(1), TaskState::Running)];
    open[0].host = Some("build-box".into());
    open[0].session = Some("default".into());
    let mut observed = Observed::default();
    observed.connected(
        Some("build-box"),
        None,
        [("p2".to_owned(), Some(AgentKind::Claude), Idle)],
    );
    let t0 = Instant::now();
    let mut timers = Timers::new();
    at(&open, ROOT, &observed, t0, &mut timers);
    assert_eq!(
        at(&open, ROOT, &observed, t0 + RUNNING_GRACE, &mut timers),
        [Step::Unreported(2)]
    );
    let mut local = [row(2, Some(1), TaskState::Running)];
    local[0].session = None;
    let mut named = Observed::default();
    named.connected(
        None,
        Some("default"),
        [("p2".to_owned(), Some(AgentKind::Claude), Idle)],
    );
    let mut timers = Timers::new();
    at(&local, ROOT, &named, t0, &mut timers);
    assert_eq!(
        at(&local, ROOT, &named, t0 + RUNNING_GRACE, &mut timers),
        [Step::Unreported(2)]
    );
}
