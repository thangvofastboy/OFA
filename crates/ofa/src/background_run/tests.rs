use super::*;
use std::time::Instant;

mod claim;
mod runs;
mod watch;

/// Polls `run` until it ends, failing the test after a bounded wait.
fn outcome<T, P>(run: &Run<T, P>) -> Result<T, Error> {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(outcome) = run.poll() {
            return outcome;
        }
        assert!(Instant::now() < deadline, "the job did not end in time");
        std::thread::yield_now();
    }
}

/// Waits, bounded, for the job's thread to end.
fn thread_ended<T, P>(run: &Run<T, P>) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !run.worker.is_finished() {
        assert!(Instant::now() < deadline, "the thread did not end in time");
        std::thread::yield_now();
    }
}
