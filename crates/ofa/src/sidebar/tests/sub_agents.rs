//! The focused Claude Code agent's sub-agents: when the sidebar asks for a
//! read, which session a read resolves, and which answer it keeps.
use super::*;
use crate::claude_session::{
    Root,
    activity::{Job, State},
    locate::{ConfigDir, ConfigOrigin, Located},
};
use crate::sidebar::sub_agents::{Focus, Read, ReadKey, SubAgents, resolve, shown};
use gpui::TestAppContext;
use serde_json::json;
use std::{
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

const INTERVAL: Duration = Duration::from_secs(5);

fn focus(pane: &str, status: AgentStatus) -> Focus {
    Focus {
        boot_id: "boot-1".into(),
        cwd_shared: false,
        endpoint: "local".into(),
        home: PathBuf::from("/home/u"),
        pane_id: pane.into(),
        socket: PathBuf::from("/run/herdr.sock"),
        status,
    }
}

fn job(label: &str, state: State) -> Job {
    Job {
        ended: None,
        label: label.into(),
        started: Some(1),
        state,
    }
}

fn located(path: &str) -> Located {
    Located {
        ambiguous: false,
        config: ConfigDir {
            dir: PathBuf::from("/home/u/.claude"),
            origin: ConfigOrigin::Default,
        },
        transcript: PathBuf::from(path),
    }
}

/// A read's answer for `focus`, as the background read gives it.
fn answer(focus: &Focus, jobs: Vec<Job>, terminal: Option<&str>) -> Read {
    Read {
        jobs,
        key: ReadKey {
            boot_id: focus.boot_id.clone(),
            endpoint: focus.endpoint.clone(),
            pane_id: focus.pane_id.clone(),
            terminal_id: terminal.map(str::to_owned),
        },
        located: Some(("session-1".into(), located("/t/session-1.jsonl"))),
        status: focus.status,
    }
}

/// Asks once for `focus` and applies `jobs` as its answer at `now`.
fn read_once(state: &mut SubAgents, focus: &Focus, jobs: Vec<Job>, now: Instant) {
    let (ask, _) = state.ask(Some(focus.clone()), false, true, now, INTERVAL);
    assert!(ask.is_some());
    state.apply(answer(focus, jobs, Some("term-1")), Some(focus), false, now);
}

#[test]
fn the_first_ask_reads_at_once_and_only_one_reads_at_a_time() {
    let mut state = SubAgents::default();
    let now = Instant::now();
    let working = focus("p1", AgentStatus::Working);
    let (ask, cleared) = state.ask(Some(working.clone()), false, true, now, INTERVAL);
    let ask = ask.unwrap();
    assert!(!cleared);
    assert_eq!(ask.pane_id, "p1");
    assert!(ask.cached.is_none() && ask.terminal_id.is_none());
    assert_eq!(state.ask(Some(working), false, true, now, INTERVAL).0, None);
}

#[test]
fn a_failed_show_gate_clears_the_rows() {
    let mut state = SubAgents::default();
    let now = Instant::now();
    let working = focus("p1", AgentStatus::Working);
    read_once(&mut state, &working, vec![job("a", State::Running)], now);
    assert_eq!(state.ask(None, false, true, now, INTERVAL), (None, true));
    assert!(state.jobs.is_empty() && state.key.is_none() && state.located.is_none());
    // Nothing held: nothing to repaint.
    assert_eq!(state.ask(None, false, true, now, INTERVAL), (None, false));
}

#[test]
fn another_pane_endpoint_or_boot_clears_and_asks_at_once() {
    let now = Instant::now();
    let working = focus("p1", AgentStatus::Working);
    let mut others = vec![focus("p2", AgentStatus::Working); 3];
    others[1] = Focus {
        endpoint: "ssh-box".into(),
        ..working.clone()
    };
    others[2] = Focus {
        boot_id: "boot-2".into(),
        ..working.clone()
    };
    for other in others {
        let mut state = SubAgents::default();
        read_once(&mut state, &working, vec![job("a", State::Running)], now);
        let (ask, cleared) = state.ask(Some(other.clone()), false, true, now, INTERVAL);
        let ask = ask.unwrap();
        assert!(cleared);
        assert!(state.jobs.is_empty());
        // Nothing of the old pane's session is handed on.
        assert!(ask.cached.is_none() && ask.terminal_id.is_none());
        assert_eq!(ask.pane_id, other.pane_id);
    }
}

#[test]
fn a_drag_freezes_the_rows() {
    let mut state = SubAgents::default();
    let now = Instant::now();
    let working = focus("p1", AgentStatus::Working);
    read_once(&mut state, &working, vec![job("a", State::Running)], now);
    let later = now + INTERVAL * 2;
    assert_eq!(state.ask(None, true, true, later, INTERVAL), (None, false));
    assert_eq!(state.jobs.len(), 1);
    // An answer that lands mid-drag is dropped without counting as read.
    let (ask, _) = state.ask(Some(working.clone()), false, true, later, INTERVAL);
    assert!(ask.is_some());
    let notify = state.apply(
        answer(
            &working,
            vec![job("a", State::Done), job("b", State::Running)],
            None,
        ),
        Some(&working),
        true,
        later,
    );
    assert!(!notify);
    assert!(!state.reading);
    assert_eq!(state.jobs, [job("a", State::Running)]);
    assert_eq!(state.read_at, Some(now));
}

#[test]
fn reads_pause_behind_other_apps_and_keep_the_rows() {
    let mut state = SubAgents::default();
    let now = Instant::now();
    let working = focus("p1", AgentStatus::Working);
    read_once(&mut state, &working, vec![job("a", State::Running)], now);
    let later = now + INTERVAL * 2;
    assert_eq!(
        state.ask(Some(working), false, false, later, INTERVAL),
        (None, false)
    );
    assert_eq!(state.jobs.len(), 1);
}

#[test]
fn reads_follow_work_status_and_time() {
    let now = Instant::now();
    let soon = now + Duration::from_secs(2);
    let later = now + INTERVAL;
    let working = focus("p1", AgentStatus::Working);
    let idle = focus("p1", AgentStatus::Idle);
    // Working: again after the interval, not before.
    let mut state = SubAgents::default();
    read_once(&mut state, &working, Vec::new(), now);
    assert!(
        state
            .ask(Some(working.clone()), false, true, soon, INTERVAL)
            .0
            .is_none()
    );
    let ask = state
        .ask(Some(working.clone()), false, true, later, INTERVAL)
        .0;
    let ask = ask.unwrap();
    // The same pane hands on what it found.
    assert_eq!(ask.terminal_id.as_deref(), Some("term-1"));
    assert_eq!(ask.cached.unwrap().0, "session-1");
    // Idle with nothing running: not again, however long.
    let mut state = SubAgents::default();
    read_once(&mut state, &idle, vec![job("a", State::Done)], now);
    assert!(
        state
            .ask(
                Some(idle.clone()),
                false,
                true,
                now + INTERVAL * 4,
                INTERVAL
            )
            .0
            .is_none()
    );
    // Idle while a teammate runs: again after the interval.
    let mut state = SubAgents::default();
    read_once(&mut state, &idle, vec![job("a", State::Running)], now);
    assert!(
        state
            .ask(Some(idle.clone()), false, true, soon, INTERVAL)
            .0
            .is_none()
    );
    assert!(
        state
            .ask(Some(idle.clone()), false, true, later, INTERVAL)
            .0
            .is_some()
    );
    // A status change reads at once.
    let mut state = SubAgents::default();
    read_once(&mut state, &idle, Vec::new(), now);
    assert!(
        state
            .ask(Some(working), false, true, soon, INTERVAL)
            .0
            .is_some()
    );
}

#[test]
fn an_empty_or_failed_read_still_counts_as_read() {
    let mut state = SubAgents::default();
    let now = Instant::now();
    let idle = focus("p1", AgentStatus::Idle);
    let (ask, _) = state.ask(Some(idle.clone()), false, true, now, INTERVAL);
    assert!(ask.is_some());
    let mut failed = answer(&idle, Vec::new(), None);
    failed.located = None;
    assert!(!state.apply(failed, Some(&idle), false, now));
    assert!(state.key.is_some());
    let soon = now + Duration::from_secs(1);
    assert!(
        state
            .ask(Some(idle), false, true, soon, INTERVAL)
            .0
            .is_none()
    );
}

#[test]
fn the_status_kept_is_the_one_asked_with() {
    let mut state = SubAgents::default();
    let now = Instant::now();
    let working = focus("p1", AgentStatus::Working);
    let idle = focus("p1", AgentStatus::Idle);
    let (ask, _) = state.ask(Some(working.clone()), false, true, now, INTERVAL);
    assert!(ask.is_some());
    // The turn ends while the read runs: the end is read next.
    state.apply(answer(&working, Vec::new(), None), Some(&idle), false, now);
    assert_eq!(state.status, Some(AgentStatus::Working));
    let soon = now + Duration::from_secs(1);
    assert!(
        state
            .ask(Some(idle), false, true, soon, INTERVAL)
            .0
            .is_some()
    );
}

#[test]
fn an_answer_for_another_pane_endpoint_or_boot_is_dropped() {
    let now = Instant::now();
    let working = focus("p1", AgentStatus::Working);
    let others = [
        focus("p2", AgentStatus::Working),
        Focus {
            endpoint: "ssh-box".into(),
            ..working.clone()
        },
        Focus {
            boot_id: "boot-2".into(),
            ..working.clone()
        },
    ];
    for other in &others {
        let mut state = SubAgents::default();
        let (ask, _) = state.ask(Some(working.clone()), false, true, now, INTERVAL);
        assert!(ask.is_some());
        let notify = state.apply(
            answer(&working, vec![job("a", State::Running)], None),
            Some(other),
            false,
            now,
        );
        assert!(!notify);
        assert!(!state.reading && state.jobs.is_empty() && state.key.is_none());
    }
    // And when no focused Claude agent is left.
    let mut state = SubAgents::default();
    state.ask(Some(working.clone()), false, true, now, INTERVAL);
    state.apply(
        answer(&working, vec![job("a", State::Running)], None),
        None,
        false,
        now,
    );
    assert!(!state.reading && state.jobs.is_empty());
}

#[test]
fn a_new_terminal_replaces_the_rows_and_repaints_by_rule() {
    let mut state = SubAgents::default();
    let now = Instant::now();
    let idle = focus("p1", AgentStatus::Idle);
    state.ask(Some(idle.clone()), false, true, now, INTERVAL);
    assert!(state.apply(
        answer(&idle, vec![job("a", State::Done)], Some("term-1")),
        Some(&idle),
        false,
        now,
    ));
    // The same rows, none running: no repaint.
    state.reading = true;
    assert!(!state.apply(
        answer(&idle, vec![job("a", State::Done)], Some("term-1")),
        Some(&idle),
        false,
        now,
    ));
    // A running one repaints every read, so its time moves.
    state.reading = true;
    assert!(state.apply(
        answer(&idle, vec![job("b", State::Running)], Some("term-2")),
        Some(&idle),
        false,
        now,
    ));
    assert!(state.apply(
        answer(&idle, vec![job("b", State::Running)], Some("term-2")),
        Some(&idle),
        false,
        now,
    ));
    assert_eq!(state.jobs, [job("b", State::Running)]);
    assert_eq!(
        state.key.as_ref().unwrap().terminal_id.as_deref(),
        Some("term-2")
    );
}

/// A Claude home whose `projects` folder holds `session`'s transcript for
/// `/work/app`.
fn claude_home(session: &str) -> (tempfile::TempDir, Vec<Root>, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let projects = dir.path().join("projects");
    let folder = projects.join(crate::teleport::claude_project_dir("/work/app"));
    std::fs::create_dir_all(&folder).unwrap();
    let transcript = folder.join(format!("{session}.jsonl"));
    std::fs::write(&transcript, "").unwrap();
    let roots = vec![Root {
        origin: ConfigOrigin::Default,
        path: projects,
    }];
    (dir, roots, transcript)
}

const SESSION: &str = "1b57a8cc-07d5-44f6-a964-35e5af9cd2da";

fn pane_info(session: Option<&str>, terminal: &str) -> serde_json::Value {
    let mut info = json!({ "pane_id": "p1", "cwd": "/work/app", "terminal_id": terminal });
    if let Some(session) = session {
        info["agent"] = json!("claude");
        info["agent_session"] = json!({ "agent": "claude", "kind": "id", "value": session });
    }
    info
}

#[test]
fn resolve_reuses_the_session_found_for_the_same_terminal() {
    let (_dir, roots, transcript) = claude_home(SESSION);
    let cached = Some((SESSION.to_owned(), located("/cached/session.jsonl")));
    let info = pane_info(Some(SESSION), "term-1");
    let (found, key) = resolve(&info, cached.clone(), Some("term-1"), &roots, false).unwrap();
    assert_eq!(found.transcript, PathBuf::from("/cached/session.jsonl"));
    assert_eq!(key.as_deref(), Some(SESSION));
    // Another terminal in the pane is looked up again.
    let (found, key) = resolve(&info, cached.clone(), Some("term-0"), &roots, false).unwrap();
    assert_eq!(
        found.transcript.canonicalize().unwrap(),
        transcript.canonicalize().unwrap()
    );
    assert_eq!(key.as_deref(), Some(SESSION));
    // So is another session Herdr names.
    let other = "2b57a8cc-07d5-44f6-a964-35e5af9cd2da";
    let info = pane_info(Some(other), "term-1");
    assert!(resolve(&info, cached, Some("term-1"), &roots, false).is_none());
}

#[test]
fn resolve_guesses_by_folder_only_when_no_other_claude_pane_shares_it() {
    let (_dir, roots, transcript) = claude_home(SESSION);
    let info = pane_info(None, "term-1");
    let (found, key) = resolve(&info, None, None, &roots, false).unwrap();
    assert_eq!(
        found.transcript.canonicalize().unwrap(),
        transcript.canonicalize().unwrap()
    );
    // A guess is never kept for the next read.
    assert_eq!(key, None);
    assert!(resolve(&info, None, None, &roots, true).is_none());
}

fn local_window(
    cx: &mut TestAppContext,
) -> (
    gpui::Entity<crate::HerdrWindow>,
    &mut gpui::VisualTestContext,
) {
    cx.add_window_view(|window, cx| {
        let mut view = layout_tests::fixture_window(window, cx);
        let mut snapshot = layout_tests::snapshot(2);
        snapshot.agents[0].focused = true;
        snapshot.focused_pane_id = Some("p0".into());
        snapshot.panes = ["p0", "p1"]
            .iter()
            .map(|pane| {
                serde_json::from_value(json!({
                    "pane_id": pane, "workspace_id": "w0", "tab_id": "t0", "label": null,
                    "cwd": format!("/work/{pane}"), "foreground_cwd": null, "focused": *pane == "p0",
                    "right_click_passthrough": false
                }))
                .unwrap()
            })
            .collect();
        view.live.snapshot = Some(Arc::new(snapshot));
        view.live.local_daemon_peer = true;
        view.live.status = crate::state::ConnectionStatus::Connected;
        view
    })
}

#[gpui::test]
fn the_focus_is_the_selected_local_hosts_focused_claude_agent(cx: &mut TestAppContext) {
    let (view, cx) = local_window(cx);
    view.update(cx, |view, _| {
        let focus = view.sub_agents_focus().unwrap();
        assert_eq!(
            (focus.pane_id.as_str(), focus.boot_id.as_str()),
            ("p0", "layout-test")
        );
        assert_eq!(focus.endpoint, crate::endpoint::LOCAL);
        assert!(!focus.cwd_shared);
    });
    // Each show gate, one at a time.
    let gates: [fn(&mut crate::HerdrWindow); 7] = [
        |view| view.config.show_sub_agents = false,
        |view| view.sidebar_visible = false,
        |view| view.live.local_daemon_peer = false,
        |view| view.live.status = crate::state::ConnectionStatus::Disconnected,
        |view| focused_agent(view).agent = Some("codex".into()),
        |view| focused_agent(view).focused = false,
        // Agent rows are not drawn.
        |view| {
            view.config.show_agents = false;
            assert!(view.config.layout.mode.lists_workspaces());
        },
    ];
    for gate in gates {
        view.update(cx, |view, _| {
            let shown = view.config.clone();
            gate(view);
            assert!(view.sub_agents_focus().is_none());
            view.config = shown;
            view.sidebar_visible = true;
            view.live.local_daemon_peer = true;
            view.live.status = crate::state::ConnectionStatus::Connected;
            let agent = focused_agent(view);
            agent.agent = Some("claude".into());
            agent.focused = true;
            assert!(view.sub_agents_focus().is_some());
        });
    }
    // Another Claude pane in the same folder.
    view.update(cx, |view, _| {
        let snapshot = Arc::make_mut(view.live.snapshot.as_mut().unwrap());
        snapshot.panes[1].cwd = Some("/elsewhere".into());
        snapshot.panes[1].foreground_cwd = Some("/work/p0".into());
        assert!(view.sub_agents_focus().unwrap().cwd_shared);
    });
}

fn focused_agent(view: &mut crate::HerdrWindow) -> &mut ClientShellAgent {
    &mut Arc::make_mut(view.live.snapshot.as_mut().unwrap()).agents[0]
}

#[test]
fn shown_lists_what_runs_and_what_ended_lately_four_at_most() {
    let now = 1_000_000;
    let ended = |label: &str, state: State, ago: Option<i64>| Job {
        ended: ago.map(|ago| now - ago),
        ..job(label, state)
    };
    let jobs = [
        job("run", State::Running),
        ended("fresh", State::Done, Some(10)),
        ended("edge", State::Failed, Some(600)),
        ended("old", State::Stopped, Some(601)),
        ended("timeless", State::Done, None),
    ];
    let (rows, hidden) = shown(&jobs, now);
    let labels: Vec<&str> = rows.iter().map(|job| job.label.as_str()).collect();
    assert_eq!((labels, hidden), (vec!["run", "fresh", "edge"], 0));
    let many: Vec<Job> = (0..7)
        .map(|i| job(&format!("j{i}"), State::Running))
        .collect();
    let (rows, hidden) = shown(&many, now);
    assert_eq!((rows.len(), hidden), (4, 3));
    assert_eq!(rows[0].label, "j0");
    assert_eq!(shown(&[], now), (Vec::new(), 0));
}

#[test]
fn an_ended_job_aging_out_repaints_once() {
    let now = 1_000_000;
    let mut state = SubAgents {
        jobs: vec![Job {
            ended: Some(now - 590),
            ..job("a", State::Done)
        }],
        ..Default::default()
    };
    assert!(state.expire(now));
    assert!(!state.expire(now + 5));
    // Ten minutes after it ended it leaves the list.
    assert!(state.expire(now + 20));
    assert!(!state.expire(now + 25));
}
