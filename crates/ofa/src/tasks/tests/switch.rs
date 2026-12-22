//! Changing the Claude profile of a running task's agent: stopped and
//! started again in its pane under the new profile, resuming its
//! conversation, with nothing else typing into the pane meanwhile. Profile
//! names are unique per test: the profiles held lately are a process-wide
//! list.
use super::profile::install_named;
use super::*;
use crate::claude_swap;
use crate::ledger::ReasonChange;
use crate::tasks::switch::switch_within;
use crate::tasks::watch::{RUNNING_GRACE, Watcher};
use crate::tasks::{ProfilePick, Switched, message, switch_profile};
use crate::teleport::claude_project_dir;
use chrono::Utc;
use herdr_client::protocol::AgentStatus::{Idle, Working};
use std::time::Duration;

const SESSION: &str = "0b7d3c1e-5f2a-4c8e-9a6b-1d2e3f405162";

/// A root running under profile `old` in `p1`, with profile `new`
/// installed too, and whose agents exit on the stop keys; `new`'s session.
fn running(fail: &str, old: &str, new: &str) -> (Fixture, PathBuf) {
    let mut fixture = Fixture::new(fail);
    install_named(&mut fixture, old);
    let session = install_named(&mut fixture, new);
    let request = StartRequest {
        profile: Some(ProfilePick::Named(old.into())),
        ..fixture.start_request(limits(3, 12, 2))
    };
    fixture.with(|env| start(env, &request)).unwrap();
    std::fs::write(fixture.home.join("exits"), "").unwrap();
    (fixture, session)
}

/// Puts task `id`'s conversation in the profile session `session`: Herdr
/// names `SESSION` for its pane when `named`, else the worktree just has a
/// transcript.
fn conversation(fixture: &Fixture, id: i64, session: &Path, named: bool) {
    let task = fixture.task(id);
    let project = session
        .join("projects")
        .join(claude_project_dir(task.worktree.as_deref().unwrap()));
    std::fs::create_dir_all(&project).unwrap();
    let pane = task.pane.unwrap();
    if named {
        std::fs::write(fixture.home.join(format!("session.{pane}")), SESSION).unwrap();
        std::fs::write(project.join(format!("{SESSION}.jsonl")), "").unwrap();
    } else {
        std::fs::write(project.join("earlier.jsonl"), "").unwrap();
    }
}

fn switch(fixture: &Fixture, id: i64, name: &str) -> Result<Switched> {
    fixture.with(|env| {
        switch_within(
            env,
            id,
            ProfilePick::Named(name.into()),
            Duration::from_millis(10),
            Duration::from_millis(300),
        )
    })
}

/// Panics unless `calls` hold a call starting with each of `wanted`, in
/// that order.
fn in_order(calls: &[String], wanted: &[&str]) {
    let mut from = 0;
    for want in wanted {
        let at = calls[from..]
            .iter()
            .position(|call| call.starts_with(want))
            .unwrap_or_else(|| panic!("no {want:?} after call {from} in {calls:#?}"));
        from += at + 1;
    }
}

fn keys_sent(fixture: &Fixture) -> bool {
    fixture
        .calls()
        .iter()
        .any(|call| call.starts_with("agent send-keys"))
}

fn held(name: &str) -> bool {
    claude_swap::busy().contains(&name.to_owned())
}

fn cancel(fixture: &Fixture, id: i64) {
    let cancelled = fixture.store().transition(
        id,
        &[TaskState::Running],
        TaskState::Cancelled,
        ReasonChange::Keep,
        Utc::now(),
    );
    assert!(cancelled.unwrap());
}

#[test]
fn the_agent_restarts_in_its_pane_under_the_new_profile_and_resumes() {
    let (fixture, session) = running("", "sw1-old", "sw1-new");
    conversation(&fixture, 1, &session, true);
    let before = fixture.calls().len();
    let switched = switch(&fixture, 1, "sw1-new").unwrap();
    assert_eq!(
        switched,
        Switched {
            profile: Some("sw1-new".into()),
            resumed: true,
        }
    );
    let calls = fixture.calls()[before..].to_vec();
    let export = format!(
        "pane run p1 export CLAUDE_CONFIG_DIR='{}'",
        session.display()
    );
    let start = format!("--pane p1 --timeout 90000 -- --resume {SESSION} --model opus");
    in_order(
        &calls,
        &[
            "agent get p1",
            "agent send-keys p1 esc",
            "agent send-keys p1 ctrl+c",
            "agent send-keys p1 ctrl+c",
            export.as_str(),
            "agent start ",
            "agent prompt p1 OFA restarted you under another Claude profile",
        ],
    );
    assert!(
        calls
            .iter()
            .any(|call| call.starts_with("agent start ") && call.ends_with(&start)),
        "{calls:#?}"
    );
    let task = fixture.task(1);
    assert_eq!(task.state, TaskState::Running);
    assert_eq!(task.profile.as_deref(), Some("sw1-new"));
    assert_eq!(task.launch_profile.as_deref(), Some("sw1-new"));
    assert!(
        fixture
            .timeline(1)
            .contains(&TimelineKind::TaskProfileChanged)
    );
    assert!(held("sw1-new"));
}

#[test]
fn without_a_session_id_it_continues_the_worktree_conversation() {
    let (fixture, session) = running("", "sw2-old", "sw2-new");
    conversation(&fixture, 1, &session, false);
    let switched = switch(&fixture, 1, "sw2-new").unwrap();
    assert!(!switched.resumed);
    assert!(fixture.calls().iter().any(
        |call| call.starts_with("agent start ") && call.ends_with("-- --continue --model opus")
    ));
}

#[test]
fn refusals_leave_the_agent_running() {
    let (fixture, _) = running("", "sw3-old", "sw3-new");
    fixture.spawn("p1", role("design", "Design it")).unwrap();
    let refused = |id, pick| {
        fixture
            .with(|env| switch_profile(env, id, pick))
            .unwrap_err()
    };
    let same = refused(1, ProfilePick::Named("sw3-old".into()));
    assert!(matches!(same, Error::SameProfile { id: 1, .. }), "{same:?}");
    let unknown = refused(1, ProfilePick::Named("sw3-nosuch".into()));
    assert!(
        matches!(unknown, Error::UnknownProfile { .. }),
        "{unknown:?}"
    );
    let other_ai = refused(2, ProfilePick::Auto);
    assert!(
        matches!(other_ai, Error::NotClaude { id: 2 }),
        "{other_ai:?}"
    );
    // The conversation is not in the new profile's session.
    let unshared = refused(1, ProfilePick::Named("sw3-new".into()));
    assert!(
        matches!(unshared, Error::ConversationNotShared { id: 1 }),
        "{unshared:?}"
    );
    assert!(!held("sw3-new"));
    assert!(!keys_sent(&fixture));
    assert_eq!(fixture.task(1).launch_profile.as_deref(), Some("sw3-old"));
}

#[test]
fn auto_picks_another_profile_than_the_current_one() {
    let (fixture, session) = running("", "sw4-old", "sw4-new");
    conversation(&fixture, 1, &session, true);
    let switched = fixture
        .with(|env| {
            switch_within(
                env,
                1,
                ProfilePick::Auto,
                Duration::from_millis(10),
                Duration::from_millis(300),
            )
        })
        .unwrap();
    assert_eq!(switched.profile.as_deref(), Some("sw4-new"));
    // Picked, not asked.
    assert_eq!(fixture.task(1).profile, None);
}

#[test]
fn a_task_that_ended_meanwhile_is_not_restarted() {
    let (fixture, session) = running("", "sw5-old", "sw5-new");
    conversation(&fixture, 1, &session, true);
    let refused = fixture.gated(
        "agent get",
        || switch(&fixture, 1, "sw5-new"),
        || cancel(&fixture, 1),
    );
    assert!(
        matches!(refused, Err(Error::Superseded { id: 1 })),
        "{refused:?}"
    );
    assert!(!keys_sent(&fixture));
    assert!(!held("sw5-new"));
}

#[test]
fn an_agent_that_does_not_stop_keeps_its_profile() {
    let (fixture, session) = running("", "sw6-old", "sw6-new");
    conversation(&fixture, 1, &session, true);
    std::fs::remove_file(fixture.home.join("exits")).unwrap();
    let refused = switch(&fixture, 1, "sw6-new").unwrap_err();
    assert!(
        matches!(refused, Error::StopFailed { id: 1 }),
        "{refused:?}"
    );
    assert!(
        !fixture
            .calls()
            .iter()
            .any(|call| call.starts_with("agent start ") && call.contains("--resume"))
    );
    assert!(!held("sw6-new"));
    assert_eq!(fixture.task(1).launch_profile.as_deref(), Some("sw6-old"));
}

#[test]
fn a_failed_start_brings_the_old_profile_back() {
    // Only the new profile's export fails.
    let (fixture, session) = running("sw7-new", "sw7-old", "sw7-new");
    conversation(&fixture, 1, &session, true);
    let old = claude_swap::session_dir(&fixture.home, "sw7-old").unwrap();
    let before = fixture.calls().len();
    let refused = switch(&fixture, 1, "sw7-new").unwrap_err();
    assert!(
        matches!(
            refused,
            Error::SwitchFailed {
                id: 1,
                restored: true,
                ..
            }
        ),
        "{refused:?}"
    );
    let calls = fixture.calls()[before..].to_vec();
    let export = format!("pane run p1 export CLAUDE_CONFIG_DIR='{}'", old.display());
    in_order(
        &calls,
        &[
            "pane run p1 export CLAUDE_CONFIG_DIR",
            export.as_str(),
            "agent start ",
            "agent prompt p1 OFA restarted",
        ],
    );
    assert!(!held("sw7-new"));
    let task = fixture.task(1);
    assert_eq!(task.state, TaskState::Running);
    assert_eq!(task.launch_profile.as_deref(), Some("sw7-old"));
}

#[test]
fn when_both_starts_fail_the_pane_is_left_at_its_shell() {
    let (fixture, session) = running("--resume", "sw8-old", "sw8-new");
    conversation(&fixture, 1, &session, true);
    let refused = switch(&fixture, 1, "sw8-new").unwrap_err();
    assert!(
        matches!(
            refused,
            Error::SwitchFailed {
                id: 1,
                restored: false,
                ..
            }
        ),
        "{refused:?}"
    );
    assert!(!held("sw8-new"));
    assert_eq!(fixture.task(1).launch_profile.as_deref(), Some("sw8-old"));
}

#[test]
fn a_task_cancelled_during_the_restart_stops_its_new_agent() {
    let (fixture, session) = running("", "sw9-old", "sw9-new");
    conversation(&fixture, 1, &session, true);
    let refused = fixture.gated(
        "agent prompt p1 OFA",
        || switch(&fixture, 1, "sw9-new"),
        || cancel(&fixture, 1),
    );
    assert!(
        matches!(refused, Err(Error::Superseded { id: 1 })),
        "{refused:?}"
    );
    in_order(
        &fixture.calls(),
        &[
            "agent start ",
            "agent prompt p1 OFA",
            "agent send-keys p1 ctrl+c",
            "agent send-keys p1 ctrl+c",
        ],
    );
    assert!(!held("sw9-new"));
    assert_eq!(fixture.task(1).launch_profile.as_deref(), Some("sw9-old"));
}

#[test]
fn while_switching_nothing_else_reaches_the_pane() {
    let (fixture, _) = running("", "sw10-old", "sw10-new");
    // A Claude sub-task in `p2`, which the watcher ends once idle a grace.
    let spawned = fixture
        .spawn(
            "p1",
            SpawnRequest {
                kind: Some("claude".into()),
                profile: Some("sw10-old".into()),
                prompt: "Build it".into(),
                ..SpawnRequest::default()
            },
        )
        .unwrap();
    assert_eq!(spawned.id, 2);
    let session = claude_swap::session_dir(&fixture.home, "sw10-new").unwrap();
    conversation(&fixture, 2, &session, true);
    let idle = agents(&[("p1", Working), ("p2", Idle)]);
    let t0 = Instant::now();
    let switched = fixture.gated(
        "agent get p2",
        || switch(&fixture, 2, "sw10-new"),
        || {
            let again = fixture.with(|env| switch_profile(env, 2, ProfilePick::Auto));
            assert!(
                matches!(again, Err(Error::SwitchInProgress { id: 2 })),
                "{again:?}"
            );
            let typed = fixture.with(|env| message(env, 2, "hello"));
            assert!(
                matches!(typed, Err(Error::SwitchInProgress { id: 2 })),
                "{typed:?}"
            );
            let mut watcher = Watcher::default();
            fixture.tick(&mut watcher, &idle, t0);
            fixture.tick(&mut watcher, &idle, t0 + RUNNING_GRACE);
            assert_eq!(state(&fixture, 2), TaskState::Running);
        },
    );
    assert!(switched.is_ok(), "{switched:?}");
    assert!(
        !fixture
            .calls()
            .iter()
            .any(|call| call.starts_with("agent prompt p2 hello"))
    );
    // Once switched, the watcher judges it again.
    let mut watcher = Watcher::default();
    fixture.tick(&mut watcher, &idle, t0);
    fixture.tick(&mut watcher, &idle, t0 + RUNNING_GRACE);
    assert_eq!(state(&fixture, 2), TaskState::FinishedUnreported);
}

#[test]
fn a_switching_parent_gets_its_notice_afterwards() {
    let (fixture, session) = running("", "sw11-old", "sw11-new");
    conversation(&fixture, 1, &session, true);
    fixture.spawn("p1", role("design", "Design it")).unwrap();
    fixture.report("p2", done("Designed")).unwrap();
    let idle = agents(&[("p1", Idle)]);
    let t0 = Instant::now();
    let switched = fixture.gated(
        "agent get p1",
        || switch(&fixture, 1, "sw11-new"),
        || {
            fixture.tick(&mut Watcher::default(), &idle, t0);
            assert_eq!(fixture.notices(), Vec::<String>::new());
            assert!(!fixture.task(2).notice_delivered);
        },
    );
    assert!(switched.is_ok(), "{switched:?}");
    fixture.tick(&mut Watcher::default(), &idle, t0);
    assert_eq!(fixture.notices().len(), 1);
}
