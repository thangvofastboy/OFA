#![cfg(unix)]
use super::super::run::run_with;
use super::*;
use std::{fs, path::Path, time::Duration};

const LONG: Duration = Duration::from_secs(10);

/// Runs `body` as a shell script handed to `sh`, rather than executing the
/// file: a freshly written executable can fail to start with "text file
/// busy" while another test's fork still holds its descriptor.
fn ask_with(dir: &Path, body: &str, timeout: Duration, user: &str) -> Result<String> {
    let path = dir.join("claude.sh");
    fs::write(&path, format!("{body}\n")).unwrap();
    run_with("sh", &[path.as_os_str()], timeout, "haiku", "SYS", user)
}

#[test]
fn the_input_goes_in_and_the_answer_comes_back_trimmed() {
    let dir = tempfile::tempdir().unwrap();
    let text = ask_with(dir.path(), "echo \"args: $*\"; cat", LONG, "hello").unwrap();
    assert!(text.contains("--model haiku"));
    assert!(text.contains("--tools"));
    assert!(text.contains("--no-session-persistence"));
    assert!(text.ends_with("hello"));
}

#[test]
fn a_failing_child_reports_its_message() {
    let dir = tempfile::tempdir().unwrap();
    let body = "echo 'not signed in' >&2; exit 3";
    let error = ask_with(dir.path(), body, LONG, "u").unwrap_err();
    assert!(matches!(error, Error::Failed { detail } if detail == "not signed in"));
}

#[test]
fn an_empty_answer_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    assert!(matches!(
        ask_with(dir.path(), "cat >/dev/null", LONG, "u"),
        Err(Error::NoAnswer)
    ));
}

#[test]
fn a_child_that_never_answers_is_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let started = std::time::Instant::now();
    let error = ask_with(dir.path(), "sleep 30", Duration::from_millis(300), "u").unwrap_err();
    assert!(matches!(error, Error::TimedOut));
    assert!(started.elapsed() < Duration::from_secs(10));
}

#[test]
fn a_missing_program_is_a_spawn_error() {
    let error = run_with("/nonexistent/claude", &[], LONG, "haiku", "S", "u").unwrap_err();
    assert!(matches!(error, Error::Spawn(_)));
}

#[test]
fn the_answer_is_bounded_and_secrets_in_it_are_masked() {
    let dir = tempfile::tempdir().unwrap();
    let body = "echo token=abc123; yes x | head -c 100000";
    let text = ask_with(dir.path(), body, LONG, "u").unwrap();
    assert!(text.len() <= MAX_OUTPUT);
    assert!(!text.contains("abc123"));
}
