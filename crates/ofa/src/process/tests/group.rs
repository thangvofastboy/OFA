//! A program that runs out of time is ended with everything it started, so
//! nothing it left behind keeps the pipes, and the reader threads, alive.

use super::*;

#[test]
fn a_timed_out_program_takes_what_it_started_with_it() {
    let dir = tempfile::tempdir().unwrap();
    let pid_file = dir.path().join("pid");
    let script = format!("sleep 30 & echo $! > '{}'; sleep 30", pid_file.display());
    let result = run_bounded(
        "sh",
        ["-c", &script],
        NONE,
        "",
        Duration::from_millis(500),
        1024,
    );
    assert!(matches!(result, Err(Error::TimedOut)), "{result:?}");
    let pid: i32 = std::fs::read_to_string(&pid_file)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    let pid = rustix::process::Pid::from_raw(pid).unwrap();
    let deadline = Instant::now() + Duration::from_secs(3);
    while rustix::process::test_kill_process(pid).is_ok() {
        assert!(
            Instant::now() < deadline,
            "the background program outlived the timeout"
        );
        thread::sleep(Duration::from_millis(20));
    }
}
