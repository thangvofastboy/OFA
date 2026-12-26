//! The scan with an injected runner standing in for the host: what it sends,
//! the system gate, and the bounds on its output and its time.
use super::*;
use herdr_client::ScriptLimits;
use scan_mod::{Scanned, scan_with};
use std::{
    io::Write,
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

const DEADLINE: Duration = Duration::from_secs(30);

/// What a fake host was given.
#[derive(Default)]
struct Seen {
    body: String,
    input: Vec<u8>,
    limits: Option<ScriptLimits>,
    calls: usize,
}

fn run_with(open: &[&str], output: Vec<u8>, deadline: Duration) -> (Result<Scanned, Error>, Seen) {
    let mut seen = Seen::default();
    let result = {
        let mut runner = |body: &str,
                          input: &[u8],
                          sink: &mut (dyn Write + Send),
                          limits: ScriptLimits,
                          _: &AtomicBool| {
            seen.calls += 1;
            seen.body = body.to_owned();
            seen.input = input.to_vec();
            seen.limits = Some(limits);
            sink.write_all(&output)
                .map_err(herdr_client::Error::ScriptOutput)?;
            Ok(output.len() as u64)
        };
        scan_with(&mut runner, open, deadline, &AtomicBool::new(false))
    };
    (result, seen)
}

fn linux(rest: &[&[&str]]) -> Vec<u8> {
    let mut bytes = record(&["U", "Linux"]);
    bytes.extend(records(rest));
    bytes
}

#[test]
fn a_host_that_is_not_linux_is_refused() {
    let (result, _) = run_with(&[], record(&["U", "Darwin"]), DEADLINE);
    assert!(matches!(result, Err(Error::NotLinux { uname }) if uname == "Darwin"));
}

#[test]
fn rows_the_host_does_not_have_are_simply_not_offered() {
    let (n, row) = row("npm");
    let path = format!("/home/u/.npm/{}", row.suffix);
    let n = n.to_string();
    let output = linux(&[
        &["F", "5"],
        &["S", &n],
        &["R", &n, &path, "1", "2", "3", "0"],
    ]);
    let scanned = run_with(&[], output, DEADLINE).0.unwrap();
    assert_eq!(scanned.free_kib, Some(5));
    assert_eq!(scanned.items.len(), 1);
    assert!(scanned.refused.is_empty());
}

#[test]
fn a_cache_a_program_uses_is_offered_busy() {
    let (n, row) = row("cargo registry cache");
    let path = format!("/home/u/.cargo/{}", row.suffix);
    let n = n.to_string();
    let output = linux(&[&["S", &n], &["R", &n, &path, "1", "2", "3", "1"]]);
    let scanned = run_with(&[], output, DEADLINE).0.unwrap();
    assert!(matches!(
        scanned.items.as_slice(),
        [RemoteItem::DevCache { busy: true, .. }]
    ));
    let target = crate::cleanup::fixtures::remote_item(scanned.items[0].clone());
    assert!(!crate::cleanup::ai_pick::is_safe_auto(
        target.target(),
        false
    ));
}

#[test]
fn the_pane_folders_go_on_stdin_and_never_in_the_script() {
    let open = ["/home/u/src/secret project", "/srv/work"];
    let (result, seen) = run_with(&open, linux(&[]), DEADLINE);
    result.unwrap();
    assert_eq!(
        seen.input,
        b"O /home/u/src/secret project\nO /srv/work\n".to_vec()
    );
    for folder in open {
        assert!(!seen.body.contains(folder));
    }
    let limits = seen.limits.unwrap();
    assert_eq!(limits.idle, scan_mod::IDLE);
    assert!(limits.output <= scan_mod::MAX_OUTPUT as u64);
}

#[test]
fn a_pane_folder_with_a_control_byte_refuses_the_run() {
    for bad in ["/home/u/a\nb", "/home/u/\u{7f}", "relative/path"] {
        let (result, seen) = run_with(&[bad], linux(&[]), DEADLINE);
        assert!(matches!(result, Err(Error::UnsafePaneFolder)), "{bad:?}");
        assert_eq!(seen.calls, 0, "nothing runs");
    }
}

#[test]
fn what_the_host_printed_wrong_fails_the_scan() {
    let (result, _) = run_with(&[], linux(&[&["Z"]]), DEADLINE);
    assert!(matches!(result, Err(Error::Output(_))));
}

#[test]
fn a_host_that_failed_fails_the_scan_with_its_cause() {
    let mut runner =
        |_: &str, _: &[u8], _: &mut (dyn Write + Send), _: ScriptLimits, _: &AtomicBool| {
            Err(herdr_client::Error::ScriptTimeout)
        };
    let result = scan_with(
        &mut runner,
        &[] as &[&str],
        DEADLINE,
        &AtomicBool::new(false),
    );
    assert!(matches!(
        result,
        Err(Error::Script(herdr_client::Error::ScriptTimeout))
    ));
}

#[test]
fn a_scan_past_its_deadline_is_stopped() {
    let started = Instant::now();
    let mut runner =
        |_: &str, _: &[u8], _: &mut (dyn Write + Send), _: ScriptLimits, stop: &AtomicBool| {
            // A host that keeps sending heartbeats: only the deadline ends it.
            while !stop.load(Ordering::Relaxed) {
                assert!(started.elapsed() < Duration::from_secs(10), "never stopped");
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(herdr_client::Error::ScriptCancelled)
        };
    let result = scan_with(
        &mut runner,
        &[] as &[&str],
        Duration::from_millis(50),
        &AtomicBool::new(false),
    );
    assert!(matches!(result, Err(Error::TimedOut)));
}

#[test]
fn a_cancelled_scan_says_so() {
    let mut runner =
        |_: &str, _: &[u8], _: &mut (dyn Write + Send), _: ScriptLimits, stop: &AtomicBool| {
            assert!(stop.load(Ordering::Relaxed));
            Err(herdr_client::Error::ScriptCancelled)
        };
    let result = scan_with(
        &mut runner,
        &[] as &[&str],
        DEADLINE,
        &AtomicBool::new(true),
    );
    assert!(matches!(result, Err(Error::Cancelled)));
}

#[test]
fn a_runner_that_panics_ends_the_scan_instead_of_hanging_it() {
    let (sent, received) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let outcome = std::panic::catch_unwind(|| {
            let mut runner =
                |_: &str,
                 _: &[u8],
                 _: &mut (dyn Write + Send),
                 _: ScriptLimits,
                 _: &AtomicBool|
                 -> herdr_client::Result<u64> { panic!("the runner failed") };
            scan_with(
                &mut runner,
                &[] as &[&str],
                DEADLINE,
                &AtomicBool::new(false),
            )
            .is_ok()
        });
        let _ = sent.send(outcome.is_err());
    });
    let panicked = received.recv_timeout(Duration::from_secs(10));
    assert_eq!(
        panicked,
        Ok(true),
        "the scan waited on its watchdog forever"
    );
}

#[test]
fn a_host_whose_ps_cannot_list_processes_says_why_its_rows_are_busy() {
    let (n, row) = row("cargo registry cache");
    let path = format!("/home/u/.cargo/{}", row.suffix);
    let n = n.to_string();
    let output = linux(&[
        &["W", "ps"],
        &["S", &n],
        &["R", &n, &path, "1", "2", "3", "1"],
    ]);
    let scanned = run_with(&[], output, DEADLINE).0.unwrap();
    assert!(scanned.ps_unsupported);
    assert!(matches!(
        scanned.items.as_slice(),
        [RemoteItem::DevCache { busy: true, .. }]
    ));
}
