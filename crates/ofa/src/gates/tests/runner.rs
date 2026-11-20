use super::*;
#[cfg(unix)]
use crate::gates::runner::execute;
use crate::gates::runner::{self as runners, e2e_line, e2e_report, review_line, review_report};
use crate::{
    company::{E2eSetup, GateTable, ReviewMode},
    policy::{self, Actor, Intent},
};
#[cfg(unix)]
use std::time::Duration;
use std::{path::Path, sync::atomic::AtomicBool};

fn words(line: &runners::Line) -> Vec<String> {
    line.args
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn e2e_runs_exactly_as_the_plan_says() {
    let setup = E2eSetup {
        env: vec!["OPENROUTER_API_KEY".into()],
        ..E2eSetup::default()
    };
    let line = e2e_line(2, "http://localhost:3000", &setup);
    assert_eq!(line.tool, "npx");
    assert_eq!(
        words(&line).join(" "),
        "e2e run --reporter junit --output .e2e/gate-2 --max-failures 5 --max-duration 900000"
    );
    assert_eq!(
        line.set,
        [
            ("E2E_TELEMETRY_DISABLED", "1".to_owned()),
            ("CI", "1".to_owned()),
            ("APP_URL", "http://localhost:3000".to_owned()),
        ]
    );
    // Only the variable's name travels; its value comes from the user.
    assert_eq!(line.pass, ["OPENROUTER_API_KEY"]);
    assert_eq!(
        e2e_report(Path::new("/w"), 2),
        Path::new("/w/.e2e/gate-2/report.json")
    );
}

#[test]
fn the_review_runs_exactly_as_the_plan_says() {
    let gates = GateTable::default().resolve();
    let output = review_report(Path::new("/state"), "run/../1", 3);
    assert_eq!(output, Path::new("/state/ocr-run1-3.json"));
    let line = review_line(Path::new("/w"), "abc123", "fix-cart", &output, &gates);
    assert_eq!(line.tool, "ocr");
    assert_eq!(
        words(&line).join(" "),
        "review --repo /w --from abc123 --to fix-cart --format json --audience agent --output /state/ocr-run1-3.json --max-tokens-budget 400000 --timeout 15"
    );
}

fn grant(intent: Intent) -> policy::Grant {
    policy::authorize(&policy::Context::default(), &Actor::User, intent).unwrap()
}

fn job(kind: GateKind, worktree: Option<PathBuf>) -> Job {
    Job {
        branch: "fix".into(),
        kind,
        output_dir: std::env::temp_dir(),
        round: 1,
        run: "r1".into(),
        settings: GateTable::default().resolve(),
        worktree,
    }
}

#[test]
fn a_run_elsewhere_or_without_its_grant_is_an_environment_error() {
    let cancelled = AtomicBool::new(false);
    let outcome = run(
        &grant(Intent::RunE2e),
        &job(GateKind::E2e, None),
        &cancelled,
    );
    assert!(matches!(outcome, Outcome::EnvError(EnvError::Remote)));
    let dir = tempfile::tempdir().unwrap();
    let outcome = run(
        &grant(Intent::RunE2e),
        &job(GateKind::Review, Some(dir.path().to_owned())),
        &cancelled,
    );
    assert!(matches!(
        outcome,
        Outcome::EnvError(EnvError::Denied(policy::Denied::Mismatch))
    ));
    // e2e needs an address to test.
    let outcome = run(
        &grant(Intent::RunE2e),
        &job(GateKind::E2e, Some(dir.path().to_owned())),
        &cancelled,
    );
    assert!(matches!(outcome, Outcome::EnvError(EnvError::NoAppUrl)));
    let mut delegated = job(GateKind::Review, Some(dir.path().to_owned()));
    delegated.settings.review_mode = ReviewMode::Delegate;
    let outcome = run(&grant(Intent::RunCodeReview), &delegated, &cancelled);
    assert!(matches!(
        outcome,
        Outcome::EnvError(EnvError::DelegateUnsupported)
    ));
}

#[cfg(unix)]
fn shell(script: &str, pass: &[&str]) -> runners::Line {
    runners::Line {
        tool: "sh",
        args: vec!["-c".into(), script.into()],
        set: vec![("CI", "1".to_owned())],
        pass: pass.iter().map(|name| (*name).to_owned()).collect(),
    }
}

#[cfg(unix)]
#[test]
fn a_tool_runs_with_bounded_output_and_only_the_variables_it_is_given() {
    let dir = tempfile::tempdir().unwrap();
    let cancelled = AtomicBool::new(false);
    let line = shell(
        "printf \"$CI:$CARGO_PKG_NAME:$CARGO_MANIFEST_DIR\"; printf oops >&2; exit 3",
        &["CARGO_PKG_NAME"],
    );
    let finished = execute(&line, dir.path(), Duration::from_secs(30), &cancelled).unwrap();
    assert_eq!(finished.code, Some(3));
    assert_eq!(String::from_utf8_lossy(&finished.stdout), "1:ofa:");
    assert_eq!(finished.quoted(), "oops");
    let line = shell("head -c 600000 /dev/zero | tr '\\0' x", &[]);
    let finished = execute(&line, dir.path(), Duration::from_secs(30), &cancelled).unwrap();
    assert_eq!(finished.stdout.len(), runners::MAX_OUTPUT);
}

#[cfg(unix)]
#[test]
fn a_missing_slow_or_cancelled_tool_is_an_environment_error() {
    let dir = tempfile::tempdir().unwrap();
    let cancelled = AtomicBool::new(false);
    let missing = runners::Line {
        tool: "ofa-no-such-gate-tool",
        args: Vec::new(),
        set: Vec::new(),
        pass: Vec::new(),
    };
    assert!(matches!(
        execute(&missing, dir.path(), Duration::from_secs(5), &cancelled),
        Err(EnvError::Missing { .. })
    ));
    let slow = shell("sleep 30", &[]);
    assert!(matches!(
        execute(&slow, dir.path(), Duration::from_millis(300), &cancelled),
        Err(EnvError::Timeout { .. })
    ));
    let stop = AtomicBool::new(true);
    assert!(matches!(
        execute(&slow, dir.path(), Duration::from_secs(30), &stop),
        Err(EnvError::Cancelled)
    ));
}
