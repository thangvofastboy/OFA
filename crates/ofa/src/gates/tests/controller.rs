//! The fix loop driven by a fake runner: outcomes are fed in by hand and
//! the commands it answers with are checked.
use super::*;
use crate::{ledger::TimelineKind, policy::Intent};

fn allow(_: Intent) -> Decision {
    Decision::Allow
}

/// The kinds the commands record.
fn recorded(commands: &[Command]) -> Vec<TimelineKind> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Record { kind, .. } => Some(*kind),
            _ => None,
        })
        .collect()
}

/// The prompts the commands send, with their intent and grant.
fn sent(commands: &[Command]) -> Vec<(Intent, String, bool)> {
    commands
        .iter()
        .filter_map(|command| match command {
            Command::Send {
                intent,
                text,
                by_user,
                ..
            } => Some((*intent, text.clone(), *by_user)),
            _ => None,
        })
        .collect()
}

fn ran(commands: &[Command]) -> Option<(GateKind, u32, bool)> {
    commands.iter().find_map(|command| match command {
        Command::Run {
            kind,
            round,
            by_user,
        } => Some((*kind, *round, *by_user)),
        _ => None,
    })
}

fn fail() -> Event {
    Event::Finished(Outcome::Fail(vec![finding("cart total")]))
}

#[test]
fn a_failed_round_keeps_its_first_findings_for_the_timeline() {
    let mut gate = reviewing(3);
    let commands = gate.handle(fail(), allow);
    let payload = commands
        .iter()
        .find_map(|command| match command {
            Command::Record {
                kind: TimelineKind::GateFailed,
                payload,
            } => Some(payload),
            _ => None,
        })
        .unwrap();
    assert_eq!(payload["top"], serde_json::json!(["cart total: boom"]));
}

/// A review loop past its first run.
fn reviewing(max_rounds: u32) -> GateLoop {
    let mut gate = GateLoop::new(GateKind::Review, max_rounds, true);
    let commands = gate.handle(Event::Start, allow);
    assert_eq!(ran(&commands), Some((GateKind::Review, 1, false)));
    assert_eq!(recorded(&commands), [TimelineKind::GateStarted]);
    gate
}

/// The agent takes the fix task and finishes it.
fn agent_turn(gate: &mut GateLoop) -> Vec<Command> {
    assert!(gate.handle(Event::Agent(Activity::Busy), allow).is_empty());
    gate.handle(Event::Agent(Activity::Idle), allow)
}

#[test]
fn a_gate_that_fails_once_passes_on_round_two() {
    let mut gate = reviewing(3);
    let commands = gate.handle(fail(), allow);
    assert_eq!(recorded(&commands), [TimelineKind::GateFailed]);
    let sends = sent(&commands);
    assert_eq!(sends.len(), 1);
    assert_eq!(sends[0].0, Intent::CreateFixTask);
    assert!(sends[0].1.contains("cart total"));
    assert!(matches!(gate.phase(), Phase::Fixing { busy: false }));
    // An agent still idle from before has not taken the task yet.
    assert!(gate.handle(Event::Agent(Activity::Idle), allow).is_empty());
    let commands = agent_turn(&mut gate);
    assert_eq!(ran(&commands), Some((GateKind::Review, 2, false)));
    let commands = gate.handle(Event::Finished(Outcome::Pass { flaky: 1 }), allow);
    assert_eq!(recorded(&commands), [TimelineKind::GatePassed]);
    assert!(commands.contains(&Command::Notify));
    assert_eq!(gate.state(), GateState::Passed { round: 2, flaky: 1 });
    assert!(gate.finished());
}

#[test]
fn a_gate_stops_once_its_rounds_are_spent() {
    let mut gate = reviewing(2);
    gate.handle(fail(), allow);
    agent_turn(&mut gate);
    let commands = gate.handle(fail(), allow);
    assert_eq!(recorded(&commands), [TimelineKind::GateFailed]);
    assert!(sent(&commands).is_empty());
    assert!(commands.contains(&Command::Notify));
    assert_eq!(
        gate.state(),
        GateState::Failed {
            round: 2,
            max: 2,
            findings: 1
        }
    );
    // The second failure is compared with the first.
    let Command::Record { payload, .. } = &commands[0] else {
        panic!("not a record");
    };
    assert_eq!(payload["previous"], 1);
}

#[test]
fn an_environment_error_stops_without_a_fix_task() {
    let mut gate = reviewing(3);
    let commands = gate.handle(
        Event::Finished(Outcome::EnvError(EnvError::Missing { tool: "ocr" })),
        allow,
    );
    assert_eq!(recorded(&commands), [TimelineKind::GateError]);
    assert!(sent(&commands).is_empty());
    assert!(commands.contains(&Command::Notify));
    assert!(matches!(gate.state(), GateState::Error { reason } if reason.contains("ocr")));
}

#[test]
fn a_denied_fix_task_stops_the_loop() {
    let mut gate = reviewing(3);
    let commands = gate.handle(fail(), |intent| match intent {
        Intent::CreateFixTask => Decision::Deny("This company denies create_fix_task".into()),
        _ => Decision::Allow,
    });
    assert!(sent(&commands).is_empty());
    assert_eq!(
        recorded(&commands),
        [TimelineKind::GateFailed, TimelineKind::GateError]
    );
    assert!(matches!(gate.phase(), Phase::Stopped(reason) if reason.contains("denies")));
    // Nothing moves a stopped loop.
    assert!(agent_turn(&mut gate).is_empty());
}

#[test]
fn a_fix_task_at_confirm_waits_for_the_user() {
    let mut gate = reviewing(3);
    let confirm = |intent| match intent {
        Intent::CreateFixTask => Decision::Confirm,
        _ => Decision::Allow,
    };
    let commands = gate.handle(fail(), confirm);
    assert!(sent(&commands).is_empty());
    assert_eq!(gate.confirming(), Some(Intent::CreateFixTask));
    assert_eq!(gate.state(), GateState::Waiting);
    let commands = gate.handle(Event::Confirmed, confirm);
    let sends = sent(&commands);
    assert_eq!(sends.len(), 1);
    // The user's confirmation grants it as the user.
    assert!(sends[0].2);
    // Declining instead stops it.
    let mut other = reviewing(3);
    other.handle(fail(), confirm);
    let commands = other.handle(Event::Declined, confirm);
    assert_eq!(recorded(&commands), [TimelineKind::GateError]);
    assert!(matches!(other.phase(), Phase::Stopped(_)));
}

#[test]
fn a_gate_at_confirm_runs_at_once_only_when_the_user_started_it() {
    let confirm_all = |_| Decision::Confirm;
    let mut clicked = GateLoop::new(GateKind::Review, 3, true);
    let commands = clicked.handle(Event::Start, confirm_all);
    assert_eq!(ran(&commands), Some((GateKind::Review, 1, true)));
    let mut automatic = GateLoop::new(GateKind::Review, 3, false);
    assert!(automatic.handle(Event::Start, confirm_all).is_empty());
    assert_eq!(automatic.confirming(), Some(Intent::RunCodeReview));
    let commands = automatic.handle(Event::Confirmed, confirm_all);
    assert_eq!(ran(&commands), Some((GateKind::Review, 1, true)));
}

#[test]
fn e2e_checks_its_setup_then_has_the_agent_write_tests_first() {
    let mut gate = GateLoop::new(GateKind::E2e, 3, true);
    assert_eq!(gate.handle(Event::Start, allow), [Command::CheckSetup]);
    let commands = gate.handle(Event::SetupChecked(true), allow);
    let sends = sent(&commands);
    assert_eq!(sends[0].0, Intent::SendPrompt);
    assert!(sends[0].1.contains(".claude/skills/e2e"));
    let commands = agent_turn(&mut gate);
    assert_eq!(ran(&commands), Some((GateKind::E2e, 1, false)));
    let commands = gate.handle(fail(), allow);
    assert!(sent(&commands)[0].1.contains("*.e2e.ts"));
}

#[test]
fn e2e_without_its_setup_shows_the_instructions_and_stops() {
    let mut gate = GateLoop::new(GateKind::E2e, 3, true);
    gate.handle(Event::Start, allow);
    let commands = gate.handle(Event::SetupChecked(false), allow);
    assert_eq!(commands[0], Command::ShowSetup);
    assert_eq!(recorded(&commands), [TimelineKind::GateError]);
    assert!(sent(&commands).is_empty());
    assert!(gate.finished());
}

#[test]
fn a_step_refused_on_the_way_stops_the_loop() {
    let mut gate = reviewing(3);
    gate.handle(fail(), allow);
    let commands = gate.handle(
        Event::Refused("Several actions are already running".into()),
        allow,
    );
    assert_eq!(recorded(&commands), [TimelineKind::GateError]);
    assert!(gate.finished());
}

#[test]
fn a_chain_takes_the_next_gate_once_one_passes_and_tells_only_its_end() {
    let (mut chain, commands) =
        Chain::start(&[GateKind::Review, GateKind::E2e], 3, true, allow).unwrap();
    assert_eq!(ran(&commands), Some((GateKind::Review, 1, false)));
    assert_eq!(chain.state(GateKind::E2e), Some(GateState::Pending));
    let commands = chain.handle(Event::Finished(Outcome::Pass { flaky: 0 }), allow);
    assert!(!commands.contains(&Command::Notify));
    assert!(commands.contains(&Command::CheckSetup));
    assert_eq!(chain.current().kind(), GateKind::E2e);
    assert!(matches!(
        chain.state(GateKind::Review),
        Some(GateState::Passed { .. })
    ));
    assert!(!chain.finished());
    let commands = chain.handle(Event::SetupChecked(false), allow);
    assert!(commands.contains(&Command::Notify));
    assert!(chain.finished());
    assert!(Chain::start(&[], 3, true, allow).is_none());
}
