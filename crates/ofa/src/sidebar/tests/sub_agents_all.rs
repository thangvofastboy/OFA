//! Sub-agents of several Claude Code agents at once: which agents are read,
//! one pass for every due one, the stamp that spares a parse, and the
//! panes opened while rows are collapsed.
use super::sub_agents::{
    BUSY, EVERY, IDLE, answer, focus, focused_agent, held, job, local_window, located, read_once,
};
use super::*;
use crate::claude_session::activity::{Job, State};
use crate::sidebar::sub_agents::{Focus, MAX_AGENTS, Read, SubAgents, parse, shown, summary};
use gpui::TestAppContext;
use std::{
    sync::Arc,
    time::{Duration, Instant},
};

fn idle_and_working() -> [Focus; 2] {
    [
        focus("p1", AgentStatus::Idle),
        focus("p2", AgentStatus::Working),
    ]
}

fn panes(asks: &[crate::sidebar::sub_agents::Ask]) -> Vec<&str> {
    asks.iter().map(|ask| ask.pane_id.as_str()).collect()
}

/// Asks for `targets` and applies `jobs` for each, as one pass.
fn pass(state: &mut SubAgents, targets: &[Focus], jobs: &[Vec<Job>], now: Instant) {
    let (asks, _) = state.ask(targets, false, true, now, EVERY);
    assert_eq!(asks.len(), targets.len());
    let reads = targets
        .iter()
        .zip(jobs)
        .map(|(target, jobs)| answer(target, jobs.clone(), Some("term-1")))
        .collect();
    state.apply(reads, targets, false, now);
}

#[test]
fn every_due_agent_is_read_in_one_pass_each_at_its_own_pace() {
    let mut state = SubAgents::default();
    let now = Instant::now();
    let targets = idle_and_working();
    let (asks, _) = state.ask(&targets, false, true, now, EVERY);
    assert_eq!(panes(&asks), ["p1", "p2"]);
    // One pass at a time.
    assert!(state.ask(&targets, false, true, now, EVERY).0.is_empty());
    let reads = targets
        .iter()
        .map(|target| answer(target, Vec::new(), None))
        .collect();
    state.apply(reads, &targets, false, now);
    assert!(!state.reading);
    let at = |state: &mut SubAgents, later: Duration| {
        let (asks, _) = state.ask(&targets, false, true, now + later, EVERY);
        state.reading = false;
        panes(&asks)
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    assert!(at(&mut state, Duration::from_secs(1)).is_empty());
    // The working one every 5 s, the idle one every 15 s.
    assert_eq!(at(&mut state, BUSY), ["p2"]);
    assert_eq!(at(&mut state, IDLE), ["p1", "p2"]);
}

#[test]
fn an_agent_gone_from_the_targets_is_dropped_with_a_repaint() {
    let mut state = SubAgents::default();
    let now = Instant::now();
    let targets = idle_and_working();
    pass(
        &mut state,
        &targets,
        &[vec![job("a", State::Running)], Vec::new()],
        now,
    );
    // Gone with rows: repaint.
    let (_, cleared) = state.ask(&targets[1..], false, true, now, EVERY);
    state.reading = false;
    assert!(cleared);
    assert_eq!(state.agents.len(), 1);
    // Gone without rows: nothing to repaint.
    let (_, cleared) = state.ask(&[], false, true, now, EVERY);
    assert!(!cleared);
    assert!(state.agents.is_empty());
}

#[test]
fn an_unchanged_session_moves_only_the_read_time() {
    let mut state = SubAgents::default();
    let now = Instant::now();
    let idle = focus("p1", AgentStatus::Idle);
    read_once(&mut state, &idle, vec![job("a", State::Done)], now);
    let later = now + IDLE;
    let (asks, _) = state.ask(std::slice::from_ref(&idle), false, true, later, EVERY);
    assert_eq!(asks.len(), 1);
    let read = Read {
        jobs: None,
        ..answer(&idle, Vec::new(), Some("term-1"))
    };
    assert!(!state.apply(vec![read], std::slice::from_ref(&idle), false, later));
    assert_eq!(held(&state, "p1").jobs, [job("a", State::Done)]);
    assert_eq!(held(&state, "p1").read_at, later);
    // A running one still repaints, so its time moves.
    let mut state = SubAgents::default();
    read_once(&mut state, &idle, vec![job("b", State::Running)], later);
    let (asks, _) = state.ask(
        std::slice::from_ref(&idle),
        false,
        true,
        later + BUSY,
        EVERY,
    );
    assert_eq!(asks.len(), 1);
    let read = Read {
        jobs: None,
        ..answer(&idle, Vec::new(), Some("term-1"))
    };
    assert!(state.apply(vec![read], &[idle], false, later + BUSY));
}

#[test]
fn an_unchanged_answer_for_an_agent_not_held_is_dropped() {
    let mut state = SubAgents::default();
    let now = Instant::now();
    let idle = focus("p1", AgentStatus::Idle);
    let read = Read {
        jobs: None,
        ..answer(&idle, Vec::new(), None)
    };
    assert!(!state.apply(vec![read], &[idle], false, now));
    assert!(state.agents.is_empty());
}

/// A session with one finished sub-agent in its folder.
fn session() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let transcript = dir.path().join("session.jsonl");
    std::fs::write(&transcript, "").unwrap();
    let folder = dir.path().join("session/subagents");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("agent-a1.jsonl"), "{}\n").unwrap();
    std::fs::write(
        folder.join("agent-a1.meta.json"),
        r#"{"description":"done","finished":true}"#,
    )
    .unwrap();
    (dir, transcript)
}

#[test]
fn a_parse_is_spared_while_the_stamp_holds_and_forced_after_a_minute() {
    let (_dir, transcript) = session();
    let found = located(transcript.to_str().unwrap());
    let now = Instant::now();
    let (jobs, parsed) = parse(&found, None, now);
    assert_eq!(jobs.unwrap().len(), 1);
    let parsed = parsed.unwrap();
    assert_eq!(parsed.0, transcript);
    // Nothing changed.
    let (jobs, kept) = parse(&found, Some(parsed.clone()), now + Duration::from_secs(59));
    assert!(jobs.is_none());
    assert_eq!(kept, Some(parsed.clone()));
    // A minute on, parsed again.
    let later = now + Duration::from_secs(60);
    let (jobs, again) = parse(&found, Some(parsed.clone()), later);
    assert!(jobs.is_some());
    assert_eq!(again.unwrap().2, later);
    // Another transcript with an equal stamp is parsed.
    let other = (transcript.with_file_name("other.jsonl"), parsed.1, now);
    assert!(parse(&found, Some(other), now).0.is_some());
    // A changed file is parsed.
    std::fs::write(&transcript, "{}\n").unwrap();
    assert!(parse(&found, Some(parsed), now).0.is_some());
}

#[test]
fn shown_takes_a_limit_and_summary_counts_what_opening_shows() {
    let now = 1_000_000;
    let mut jobs: Vec<Job> = (0..5)
        .map(|i| job(&format!("r{i}"), State::Running))
        .collect();
    jobs.push(Job {
        ended: Some(now - 60),
        ..job("recent", State::Done)
    });
    jobs.push(Job {
        ended: Some(now - 3_600),
        ..job("old", State::Done)
    });
    let (rows, hidden) = shown(&jobs, now, 2);
    assert_eq!((rows.len(), hidden), (2, 4));
    let (rows, hidden) = shown(&jobs, now, usize::MAX);
    assert_eq!((rows.len(), hidden), (6, 0));
    assert_eq!(summary(&jobs, now), (5, 6));
    assert_eq!(summary(&[], now), (0, 0));
}

#[test]
fn toggle_opens_and_closes_only_a_held_pane() {
    let mut state = SubAgents::default();
    let now = Instant::now();
    assert!(!state.toggle("p1"));
    assert!(state.open.is_empty());
    read_once(&mut state, &focus("p1", AgentStatus::Idle), Vec::new(), now);
    assert!(state.toggle("p1"));
    assert!(state.open.contains("p1"));
    assert!(state.toggle("p1"));
    assert!(state.open.is_empty());
}

#[test]
fn an_open_pane_closes_when_it_is_dropped() {
    let now = Instant::now();
    let working = focus("p1", AgentStatus::Working);
    let gone: [Vec<Focus>; 3] = [
        Vec::new(),
        vec![Focus {
            boot_id: "boot-2".into(),
            ..working.clone()
        }],
        vec![Focus {
            endpoint: "ssh-box".into(),
            ..working.clone()
        }],
    ];
    for targets in gone {
        let mut state = SubAgents::default();
        pass(
            &mut state,
            &[working.clone(), focus("p2", AgentStatus::Idle)],
            &[Vec::new(), Vec::new()],
            now,
        );
        assert!(state.toggle("p1") && state.toggle("p2"));
        let mut targets = targets;
        targets.push(focus("p2", AgentStatus::Idle));
        state.ask(&targets, false, true, now, EVERY);
        assert!(!state.open.contains("p1"));
        assert!(state.open.contains("p2"));
        assert!(state.open.len() <= state.agents.len());
    }
}

#[gpui::test]
fn every_claude_agent_is_a_target_the_focused_first(cx: &mut TestAppContext) {
    let (view, cx) = local_window(cx);
    view.update(cx, |view, _| {
        let ids = |view: &crate::HerdrWindow| {
            view.sub_agents_targets()
                .into_iter()
                .map(|target| target.pane_id)
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(view), ["p0"]);
        view.config.show_sub_agents_all = true;
        assert_eq!(ids(view), ["p0", "p1"]);
        // The focused one leads wherever the snapshot lists it.
        let snapshot = Arc::make_mut(view.live.snapshot.as_mut().unwrap());
        snapshot.agents.swap(0, 1);
        assert_eq!(ids(view), ["p0", "p1"]);
        // Another kind of agent is never one.
        focused_agent(view).agent = Some("codex".into());
        assert_eq!(ids(view), ["p0"]);
        focused_agent(view).agent = Some("claude".into());
        // At most MAX_AGENTS.
        let snapshot = Arc::make_mut(view.live.snapshot.as_mut().unwrap());
        let extra = snapshot.agents[1].clone();
        for n in 0..MAX_AGENTS + 3 {
            let mut agent = extra.clone();
            agent.pane_id = format!("x{n}");
            agent.focused = false;
            snapshot.agents.push(agent);
        }
        let all = ids(view);
        assert_eq!(all.len(), MAX_AGENTS);
        assert_eq!(all[0], "p0");
        // The show gates still hold for all of them.
        view.config.show_sub_agents = false;
        assert!(ids(view).is_empty());
    });
}

#[gpui::test]
fn rows_are_held_only_for_agents_whose_sub_agents_show(cx: &mut TestAppContext) {
    let (view, cx) = local_window(cx);
    view.update(cx, |view, _| {
        let now = Instant::now();
        let targets = view.sub_agents_targets();
        let mut both = targets.clone();
        both.push(Focus {
            pane_id: "p1".into(),
            ..targets[0].clone()
        });
        pass(
            &mut view.sub_agents,
            &both,
            &[
                vec![job("a", State::Running)],
                vec![job("b", State::Running)],
            ],
            now,
        );
        assert!(view.sub_agents_held("p0").is_some());
        // Focused only: another agent's held rows are not drawn.
        assert!(view.sub_agents_held("p1").is_none());
        view.config.show_sub_agents_all = true;
        // Four rows for the focused agent, two for another.
        let limit = |view: &crate::HerdrWindow, pane| view.sub_agents_held(pane).unwrap().1;
        assert_eq!((limit(view, "p0"), limit(view, "p1")), (4, 2));
        // Flagged focused, but not in the focused pane: another's limit.
        Arc::make_mut(view.live.snapshot.as_mut().unwrap()).agents[1].focused = true;
        assert_eq!(limit(view, "p1"), 2);
    });
}
