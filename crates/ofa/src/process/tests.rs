#![allow(clippy::unwrap_used)]
use super::*;
#[cfg(unix)]
use std::time::Instant;

#[cfg(unix)]
mod group;
#[cfg(unix)]
mod patient;

const NONE: [(&str, &str); 0] = [];
const LONG: Duration = Duration::from_secs(10);

#[cfg(unix)]
#[test]
fn input_goes_in_and_both_outputs_come_back() {
    let env = [("OFA_PROCESS_TEST", "set")];
    let output = run_bounded(
        "sh",
        ["-c", "cat; echo \"$OFA_PROCESS_TEST\" >&2"],
        env,
        "hello",
        LONG,
        1024,
    )
    .unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"hello");
    assert_eq!(output.stderr, b"set\n");
    assert!(!output.truncated);
}

#[cfg(unix)]
#[test]
fn a_program_past_its_time_is_stopped() {
    let started = Instant::now();
    let result = run_bounded("sleep", ["30"], NONE, "", Duration::from_millis(300), 1024);
    assert!(matches!(result, Err(Error::TimedOut)), "{result:?}");
    assert!(started.elapsed() < Duration::from_secs(5));
}

/// A program the run's program left in the background holds the output; the
/// run gives up after a short grace instead of waiting for it.
#[cfg(unix)]
#[test]
fn output_held_by_a_background_program_does_not_hang_the_run() {
    let started = Instant::now();
    let result = run_bounded("sh", ["-c", "sleep 4 & echo hi"], NONE, "", LONG, 1024);
    assert!(
        matches!(result, Err(Error::Held { status }) if status.success()),
        "{result:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(4));
}

#[cfg(unix)]
#[test]
fn output_past_the_cap_is_cut_and_said_to_be() {
    let output = run_bounded("sh", ["-c", "head -c 5000 /dev/zero"], NONE, "", LONG, 100).unwrap();
    assert_eq!(output.stdout.len(), 100);
    assert!(output.truncated);
}

#[test]
fn a_missing_program_keeps_not_found_for_a_fallback() {
    let result = run_bounded("ofa-no-such-program", ["x"], NONE, "", LONG, 100);
    match result {
        Err(Error::Spawn(source)) => assert_eq!(source.kind(), std::io::ErrorKind::NotFound),
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_complaint_is_one_bounded_line() {
    let said = format!("FATAL\n  not   logged in\t\u{7}{}", "x".repeat(1_000));
    let cleaned = complaint(said.as_bytes());
    assert!(cleaned.starts_with("FATAL not logged in x"), "{cleaned}");
    assert!(!cleaned.chars().any(char::is_control));
    assert_eq!(cleaned.chars().count(), MAX_COMPLAINT);
    assert_eq!(complaint(b"  \n "), "");
}
