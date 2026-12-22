//! A root is the user's: the watcher never ends one, idle, gone or stuck
//! starting. A task whose agent is up after the starting grace is running,
//! however its launch ended.
use super::watch::{ROOT, at, row, seen};
use super::*;
use crate::ledger::{NewTask, TaskLaunch};
use crate::tasks::watch::{RUNNING_GRACE, STARTING_GRACE, Step, Timers, Watcher};
use chrono::Utc;
use herdr_client::protocol::AgentStatus::{Idle, Working};

#[test]
fn a_root_stuck_starting_is_left_to_the_user() {
    let mut unlaunched = row(1, None, TaskState::Starting);
    unlaunched.pane = None;
    let gone = row(5, None, TaskState::Starting);
    let open = [unlaunched, gone];
    let t0 = Instant::now();
    let mut timers = Timers::new();
    at(&open, &[], &seen(&[]), t0, &mut timers);
    assert_eq!(
        at(&open, &[], &seen(&[]), t0 + STARTING_GRACE * 3, &mut timers),
        []
    );
}

#[test]
fn a_starting_task_with_a_live_agent_runs_after_the_grace_only() {
    let open = [row(2, Some(1), TaskState::Starting)];
    let live = seen(&[("p2", Working)]);
    let t0 = Instant::now();
    let mut timers = Timers::new();
    // Its launch may still be marking it running: leave it be until then.
    assert_eq!(at(&open, ROOT, &live, t0, &mut timers), []);
    let early = t0 + STARTING_GRACE - std::time::Duration::from_millis(1);
    assert_eq!(at(&open, ROOT, &live, early, &mut timers), []);
    assert_eq!(
        at(&open, ROOT, &live, t0 + STARTING_GRACE, &mut timers),
        [Step::Adopt(2)]
    );
}

#[test]
fn an_agent_that_shows_late_gets_a_full_grace_before_it_is_adopted() {
    let open = [row(2, Some(1), TaskState::Starting)];
    let t0 = Instant::now();
    let mut timers = Timers::new();
    // No agent for almost the whole grace: its launcher is still at work.
    at(&open, ROOT, &seen(&[]), t0, &mut timers);
    let up = t0 + STARTING_GRACE - std::time::Duration::from_millis(1);
    let live = seen(&[("p2", Working)]);
    assert_eq!(at(&open, ROOT, &live, up, &mut timers), []);
    assert_eq!(
        at(
            &open,
            ROOT,
            &live,
            t0 + STARTING_GRACE * 2 - std::time::Duration::from_millis(2),
            &mut timers
        ),
        [],
        "the launcher may still mark it running"
    );
    assert_eq!(
        at(&open, ROOT, &live, up + STARTING_GRACE, &mut timers),
        [Step::Adopt(2)]
    );
}

#[test]
fn a_launch_cut_short_by_a_quit_app_runs_once_its_agent_shows() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    let task = NewTask {
        repo: fixture.repo.to_string_lossy().into_owned(),
        title: "half".into(),
        prompt: "half".into(),
        role: None,
        kind: "claude".into(),
        model: None,
        effort: None,
        profile: None,
        retry_of: None,
    };
    let mut store = fixture.store();
    let half = store.insert_child(1, &task, None, Utc::now()).unwrap();
    // The app quit after the agent started, before it marked the task running.
    let launch = TaskLaunch {
        pane: Some("p9".into()),
        ..TaskLaunch::default()
    };
    assert!(store.set_launch(half.id, &launch, Utc::now()).unwrap());
    let started_at = store.task(half.id).unwrap().unwrap().started_at;
    let mut watcher = Watcher::default();
    let t0 = Instant::now();
    let live = agents(&[("p1", Working), ("p9", Working)]);
    fixture.tick(&mut watcher, &live, t0);
    assert_eq!(state(&fixture, half.id), TaskState::Starting);
    fixture.tick(&mut watcher, &live, t0 + STARTING_GRACE);
    let adopted = fixture.task(half.id);
    assert_eq!(adopted.state, TaskState::Running);
    assert_eq!(adopted.started_at, started_at, "kept");
}

#[test]
fn a_gone_root_keeps_its_notices_owed_and_its_children_running() {
    let fixture = Fixture::new("");
    fixture.root(limits(3, 12, 2));
    fixture.spawn("p1", kind("claude", "a")).unwrap();
    fixture.spawn("p1", kind("claude", "b")).unwrap();
    fixture.report("p2", done("a done")).unwrap();
    let mut watcher = Watcher::default();
    let t0 = Instant::now();
    // The root's agent left; task 3 still works.
    let observed = agents(&[("p3", Working)]);
    for at in [t0, t0 + RUNNING_GRACE * 2, t0 + RUNNING_GRACE * 20] {
        fixture.tick(&mut watcher, &observed, at);
    }
    assert_eq!(state(&fixture, 1), TaskState::Running);
    assert_eq!(state(&fixture, 3), TaskState::Running);
    assert!(!fixture.task(2).notice_delivered, "owed");
    assert_eq!(fixture.notices(), Vec::<String>::new());
    // The same for a root that went idle and waits on the user.
    let idle = agents(&[("p1", Idle), ("p3", Working)]);
    fixture.tick(&mut watcher, &idle, t0 + RUNNING_GRACE * 40);
    assert_eq!(state(&fixture, 1), TaskState::Running);
}
