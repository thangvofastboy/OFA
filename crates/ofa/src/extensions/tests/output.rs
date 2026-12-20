//! A tool's output is read lossily and its run is bounded even when
//! something it started keeps the pipes open.
use super::*;
#[cfg(unix)]
use std::time::{Duration, Instant};

#[cfg(unix)]
#[test]
fn a_stray_byte_keeps_the_rest_of_the_output() {
    let text = cli::run("sh", &["-c", r"printf 'ok\377end'"]).expect("an answer");
    assert_eq!(text, "ok\u{FFFD}end");
}

#[cfg(unix)]
#[test]
fn a_failure_reports_its_last_complaint() {
    let error =
        cli::run("sh", &["-c", "echo first >&2; echo last >&2; exit 4"]).expect_err("a failure");
    assert!(
        matches!(&error, Error::Failed { code: 4, detail, .. } if detail == "last"),
        "{error:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_background_child_holding_the_output_does_not_hang_the_run() {
    let start = Instant::now();
    let result = cli::run("sh", &["-c", "sleep 30 & echo hi"]);
    assert!(result.is_ok(), "{result:?}");
    assert!(start.elapsed() < Duration::from_secs(15));
}

#[test]
fn a_missing_tool_is_missing() {
    let error = cli::run("ofa-no-such-program-for-tests", &[]).expect_err("no program");
    assert!(matches!(error, Error::Missing(_)), "{error:?}");
}
