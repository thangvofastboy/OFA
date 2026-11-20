use super::*;
#[cfg(unix)]
use crate::gates::runner::run_checks;
use crate::gates::{runner::checks_line, sanitize::fix_prompt};
#[cfg(unix)]
use std::sync::atomic::AtomicBool;

#[test]
fn the_command_runs_through_the_shell_with_ci_set() {
    let line = checks_line("cargo test");
    assert_eq!(line.tool, if cfg!(windows) { "cmd" } else { "sh" });
    assert_eq!(line.args.last().unwrap(), "cargo test");
    assert_eq!(line.set, [("CI", "1".to_owned())]);
    assert!(line.pass.is_empty());
}

#[cfg(unix)]
fn run(command: &str) -> Result<Outcome, EnvError> {
    let dir = tempfile::tempdir().unwrap();
    run_checks(
        &checks_line(command),
        command,
        dir.path(),
        &AtomicBool::new(false),
    )
}

#[cfg(unix)]
#[test]
fn exit_zero_passes_and_another_code_fails_with_the_output() {
    assert!(matches!(run("true"), Ok(Outcome::Pass { flaky: 0 })));
    let Ok(Outcome::Fail(findings)) = run("echo broken >&2; exit 3") else {
        panic!("expected a failure");
    };
    assert_eq!(findings.len(), 1);
    assert!(findings[0].title.contains("exited with code 3"));
    assert!(findings[0].detail.contains("broken"));
}

#[cfg(unix)]
#[test]
fn a_command_that_cannot_be_executed_is_an_environment_error_with_its_output() {
    assert!(matches!(
        run("echo nope >&2; exit 126"),
        Err(EnvError::Exit { code: 126, .. })
    ));
}

#[cfg(unix)]
#[test]
fn a_command_the_shell_cannot_run_is_an_environment_error() {
    assert!(matches!(
        run("definitely-not-a-command-xyz"),
        Err(EnvError::NoChecksCommand)
    ));
}

#[test]
fn the_fix_task_quotes_the_output_fenced_and_forbids_weakening_checks() {
    let found = Finding {
        title: "`cargo test` exited with code 101".into(),
        detail: "test result: FAILED".into(),
        ..Finding::default()
    };
    let prompt = fix_prompt(GateKind::Checks, 1, 3, &[found]);
    assert!(prompt.contains("The checks quality gate failed"));
    assert!(prompt.contains("- Command: `cargo test` exited with code 101"));
    assert!(prompt.contains("test result: FAILED"));
    assert!(prompt.contains("BEGIN UNTRUSTED_"));
    assert!(prompt.contains("Do not edit the command, skip or delete a test"));
}

#[test]
fn the_gate_has_a_word_an_intent_and_a_place_in_the_order() {
    assert_eq!(GateKind::parse("checks"), Some(GateKind::Checks));
    assert_eq!(GateKind::Checks.key(), "checks");
    assert_eq!(GateKind::ALL[0], GateKind::Checks);
    assert_eq!(
        GateKind::Checks.intent().action(),
        Some(crate::company::Action::RunChecks)
    );
    assert!(!GateKind::Checks.intent().spends());
    let gates = crate::company::GateTable {
        checks: Some(true),
        ..Default::default()
    }
    .resolve();
    assert!(GateKind::Checks.enabled(&gates) && gates.any());
}
