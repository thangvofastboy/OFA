//! The stop sequence through real pidfds, on children these tests spawn
//! and reap themselves. `exec` keeps each child a single process, so no
//! grandchild outlives a test.
use crate::junk::{
    classify::{Candidate, Candidates, Why},
    facts::{ProcKey, Stat},
    kinds::Kind,
    stop::{Fate, Left, stop},
};
use std::{
    os::unix::process::ExitStatusExt,
    process::{Child, Command, ExitStatus},
    time::Duration,
};

/// A spawned child, killed and reaped if a test ends before it does.
struct Spawned(Child);

impl Spawned {
    fn new(script: &str) -> Self {
        Self(
            Command::new("sh")
                .args(["-c", script])
                .spawn()
                .expect("spawned"),
        )
    }

    fn targets(&self) -> Candidates {
        let pid = self.0.id();
        // `sh` has exec'd by the time its stat names the new program.
        let stat = (0..500)
            .find_map(|_| {
                let text = std::fs::read_to_string(format!("/proc/{pid}/stat")).expect("stat");
                if text.contains("(sleep)") {
                    return Some(Stat::parse(&text));
                }
                std::thread::sleep(Duration::from_millis(10));
                None
            })
            .expect("exec'd within 5 s");
        let key = ProcKey {
            pid,
            ticks: stat.ticks.expect("ticks"),
        };
        let candidate = Candidate {
            daemon: None,
            why: Why::ClosedPane {
                kind: Kind::DevServer,
            },
        };
        Candidates::from([(key, candidate)])
    }

    fn reaped(&mut self) -> ExitStatus {
        self.0.wait().expect("reaped")
    }
}

impl Drop for Spawned {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}

fn run(targets: &Candidates, fresh: &Candidates, term: Duration) -> Vec<Fate> {
    stop(
        targets,
        std::process::id(),
        term,
        || Ok(fresh.clone()),
        || false,
    )
    .expect("pidfd is supported")
    .into_values()
    .collect()
}

#[test]
fn term_stops_a_real_child() {
    let mut child = Spawned::new("exec sleep 600");
    let targets = child.targets();
    assert_eq!(
        run(&targets, &targets, Duration::from_secs(5)),
        [Fate::Stopped]
    );
    assert_eq!(
        child.reaped().signal(),
        Some(rustix::process::Signal::TERM.as_raw())
    );
}

#[test]
fn kill_stops_a_real_child_that_ignores_term() {
    let mut child = Spawned::new("trap '' TERM; exec sleep 600");
    let targets = child.targets();
    assert_eq!(
        run(&targets, &targets, Duration::from_secs(1)),
        [Fate::Forced]
    );
    assert_eq!(
        child.reaped().signal(),
        Some(rustix::process::Signal::KILL.as_raw())
    );
}

#[test]
fn a_real_child_no_longer_junk_is_not_signalled() {
    let mut child = Spawned::new("exec sleep 600");
    let targets = child.targets();
    assert_eq!(
        run(&targets, &Candidates::new(), Duration::from_secs(1)),
        [Fate::Left(Left::Changed)]
    );
    assert!(matches!(child.0.try_wait(), Ok(None)), "still running");
}
