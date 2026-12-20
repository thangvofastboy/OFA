//! Running `swap.js` is bounded: a hung run ends, a failed one says why.
use super::*;
use crate::claude_swap::session::run_swap;
use std::time::Duration;
#[cfg(unix)]
use std::time::Instant;

#[cfg(unix)]
fn script(dir: &Path, body: &str) -> PathBuf {
    let path = dir.join("swap.sh");
    fs::write(&path, body).unwrap();
    path
}

fn failed(detail: String) -> Error {
    Error::Switch {
        profile: "work".into(),
        detail,
    }
}

#[cfg(unix)]
#[test]
fn a_hung_swap_js_is_ended_at_its_time_limit() {
    let dir = tempfile::tempdir().unwrap();
    let swap = script(dir.path(), "sleep 30\n");
    let start = Instant::now();
    let result = run_swap(
        "sh",
        &swap,
        &["swap", "work"],
        Duration::from_millis(200),
        failed,
    );
    assert!(matches!(result, Err(Error::TimedOut { .. })), "{result:?}");
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[cfg(unix)]
#[test]
fn a_failing_swap_js_reports_its_complaint_and_a_good_one_succeeds() {
    let dir = tempfile::tempdir().unwrap();
    let bad = script(dir.path(), "echo \"no such profile $2\" >&2\nexit 2\n");
    match run_swap(
        "sh",
        &bad,
        &["swap", "work"],
        Duration::from_secs(10),
        failed,
    ) {
        Err(Error::Switch { detail, .. }) => assert_eq!(detail, "no such profile work"),
        other => panic!("{other:?}"),
    }
    let good = script(dir.path(), "exit 0\n");
    assert!(
        run_swap(
            "sh",
            &good,
            &["swap", "work"],
            Duration::from_secs(10),
            failed
        )
        .is_ok()
    );
}

#[test]
fn a_missing_program_is_a_run_error() {
    let result = run_swap(
        "ofa-no-such-program-for-tests",
        Path::new("/nonexistent/swap.js"),
        &[],
        Duration::from_secs(1),
        failed,
    );
    assert!(matches!(result, Err(Error::Run { .. })), "{result:?}");
}
