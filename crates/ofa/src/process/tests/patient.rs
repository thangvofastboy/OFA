use super::*;

fn refused(_: &mut Child) -> std::io::Result<()> {
    Err(std::io::Error::from_raw_os_error(1)) // EPERM
}

fn sh(script: &str) -> Command {
    let mut command = Command::new("/bin/sh");
    command.args(["-c", script]);
    command
}

#[test]
fn a_program_whose_kill_is_refused_is_waited_on_and_its_end_kept() {
    let start = Instant::now();
    let ended = run_unpiped(
        sh("sleep 0.5; echo done; echo failed >&2; exit 3"),
        Duration::from_millis(50),
        1024,
        refused,
    )
    .unwrap();
    assert!(start.elapsed() >= Duration::from_millis(400));
    assert_eq!(ended.status.code(), Some(3));
    assert_eq!(ended.stderr, b"failed\n");
}

#[test]
fn a_program_whose_kill_works_is_timed_out() {
    let start = Instant::now();
    let ran = run_unpiped(sh("sleep 20"), Duration::from_millis(50), 1024, end);
    assert!(matches!(ran, Err(Error::TimedOut)));
    assert!(start.elapsed() < Duration::from_secs(10));
}

#[test]
fn nothing_it_writes_to_goes_through_a_pipe_and_only_the_end_comes_back() {
    let script = "head -c 5000 /dev/zero | tr '\\0' a >&2; echo ' the end' >&2; \
                  echo out; exit 0";
    let ended = run_unpiped(sh(script), LONG, 100, end).unwrap();
    assert!(ended.status.success());
    assert_eq!(ended.stderr.len(), 100);
    assert!(
        ended.stderr.ends_with(b"a the end\n"),
        "{:?}",
        String::from_utf8_lossy(&ended.stderr)
    );
    // Neither its input nor its outputs are pipes.
    let ended = run_unpiped(
        sh("for fd in 0 1 2; do [ -p /proc/self/fd/$fd ] && echo \"pipe $fd\" >&2; done; exit 0"),
        LONG,
        100,
        end,
    )
    .unwrap();
    assert_eq!(String::from_utf8_lossy(&ended.stderr), "");
}
