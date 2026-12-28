//! The stop sequence over fakes that record every call, so each test can
//! assert what was signalled and in which order. The fake refuses a pid
//! that is not positive, so a group or broadcast signal fails the test.
use super::classify::{ME, World};
use crate::junk::{
    Error,
    classify::{Candidate, Candidates, Why},
    facts::ProcKey,
    kinds::Kind,
    stop::{Fate, Fates, Fault, KILL_WAIT, Left, MAX_PROCESSES, Ops, POLL, Signal, stop_with},
};
use std::{
    cell::{Cell, RefCell},
    collections::{HashSet, VecDeque},
    time::Duration,
};

const TERM: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
enum Call {
    Open(i32),
    Recheck,
    Signal(i32, Signal),
    Wait(Vec<i32>),
}

#[derive(Default)]
struct Fake {
    calls: RefCell<Vec<Call>>,
    cancel_at_wait: bool,
    cancelled: Cell<bool>,
    denied: HashSet<i32>,
    exited: RefCell<HashSet<i32>>,
    gone_at_open: HashSet<i32>,
    gone_at_term: HashSet<i32>,
    ignores_term: HashSet<i32>,
    open_fails: HashSet<i32>,
    /// Answers for the re-checks in turn; once empty, the targets again.
    rechecks: RefCell<VecDeque<Result<Candidates, Error>>>,
    survives_kill: HashSet<i32>,
    unsupported_at: Option<i32>,
}

impl Fake {
    fn calls(&self) -> Vec<Call> {
        self.calls.borrow().clone()
    }

    fn signals(&self) -> Vec<(i32, Signal)> {
        self.calls()
            .into_iter()
            .filter_map(|call| match call {
                Call::Signal(pid, signal) => Some((pid, signal)),
                _ => None,
            })
            .collect()
    }

    fn open(&self, pid: i32) -> Result<i32, Fault> {
        assert!(pid > 1, "opened pid {pid}");
        self.calls.borrow_mut().push(Call::Open(pid));
        if self.unsupported_at == Some(pid) {
            return Err(Fault::Unsupported);
        }
        if self.gone_at_open.contains(&pid) {
            return Err(Fault::Gone);
        }
        if self.open_fails.contains(&pid) {
            return Err(Fault::Other(std::io::Error::other("fake")));
        }
        Ok(pid)
    }

    fn recheck(&self, targets: &Candidates) -> Result<Candidates, Error> {
        self.calls.borrow_mut().push(Call::Recheck);
        self.rechecks
            .borrow_mut()
            .pop_front()
            .unwrap_or_else(|| Ok(targets.clone()))
    }

    fn signal(&self, pid: i32, signal: Signal) -> Result<(), Fault> {
        assert!(pid > 1, "signalled pid {pid}");
        self.calls.borrow_mut().push(Call::Signal(pid, signal));
        if self.denied.contains(&pid) {
            return Err(Fault::Denied);
        }
        if signal == Signal::Term && self.gone_at_term.contains(&pid) {
            return Err(Fault::Gone);
        }
        let stays = match signal {
            Signal::Term => self.ignores_term.contains(&pid),
            Signal::Kill => self.survives_kill.contains(&pid),
        };
        if !stays {
            self.exited.borrow_mut().insert(pid);
        }
        Ok(())
    }

    fn wait(&self, pids: &[&i32], step: Duration) -> Vec<bool> {
        assert_eq!(step, POLL);
        let pids: Vec<i32> = pids.iter().map(|pid| **pid).collect();
        self.calls.borrow_mut().push(Call::Wait(pids.clone()));
        if self.cancel_at_wait {
            self.cancelled.set(true);
        }
        let exited = self.exited.borrow();
        pids.iter().map(|pid| exited.contains(pid)).collect()
    }

    fn run(&self, targets: &Candidates) -> Result<Fates, Error> {
        stop_with(
            targets,
            ME,
            TERM,
            Ops {
                open: |pid| self.open(pid),
                recheck: || self.recheck(targets),
                signal: |pid: &i32, signal| self.signal(*pid, signal),
                wait: |pids: &[&i32], step| self.wait(pids, step),
            },
            || self.cancelled.get(),
        )
    }
}

fn junk() -> Candidate {
    Candidate {
        daemon: None,
        why: Why::ClosedPane {
            kind: Kind::DevServer,
        },
    }
}

fn key(pid: u32, ticks: u64) -> ProcKey {
    ProcKey { pid, ticks }
}

fn targets(keys: &[ProcKey]) -> Candidates {
    keys.iter().map(|key| (*key, junk())).collect()
}

fn steps(total: Duration) -> usize {
    usize::try_from(total.as_millis().div_ceil(POLL.as_millis())).expect("small")
}

fn waits(calls: &[Call]) -> usize {
    calls
        .iter()
        .filter(|call| matches!(call, Call::Wait(_)))
        .count()
}

const A: ProcKey = ProcKey {
    pid: 700,
    ticks: 7000,
};

#[test]
fn a_process_that_exits_on_term_is_stopped_after_one_check() {
    let fake = Fake::default();
    let fates = fake.run(&targets(&[A])).expect("ran");
    assert_eq!(fates.get(&A), Some(&Fate::Stopped));
    assert_eq!(
        fake.calls(),
        [
            Call::Open(700),
            Call::Recheck,
            Call::Signal(700, Signal::Term),
            Call::Wait(vec![700]),
        ]
    );
}

#[test]
fn a_process_that_outlives_term_is_checked_again_then_killed() {
    let fake = Fake {
        ignores_term: HashSet::from([700]),
        ..Fake::default()
    };
    let fates = fake.run(&targets(&[A])).expect("ran");
    assert_eq!(fates.get(&A), Some(&Fate::Forced));
    let calls = fake.calls();
    let kill = calls
        .iter()
        .position(|call| *call == Call::Signal(700, Signal::Kill))
        .expect("killed");
    assert_eq!(calls[kill - 1], Call::Recheck, "{calls:?}");
    assert_eq!(waits(&calls[..kill]), steps(TERM));
    assert_eq!(waits(&calls[kill..]), 1);
}

#[test]
fn a_process_that_outlives_kill_failed() {
    let fake = Fake {
        ignores_term: HashSet::from([700]),
        survives_kill: HashSet::from([700]),
        ..Fake::default()
    };
    let fates = fake.run(&targets(&[A])).expect("ran");
    assert_eq!(fates.get(&A), Some(&Fate::Failed));
    let calls = fake.calls();
    let kill = calls
        .iter()
        .position(|call| *call == Call::Signal(700, Signal::Kill))
        .expect("killed");
    assert_eq!(waits(&calls[kill..]), steps(KILL_WAIT));
}

#[test]
fn a_start_time_changed_before_term_signals_nothing() {
    let fake = Fake::default();
    let reused = key(A.pid, A.ticks + 1);
    fake.rechecks.borrow_mut().push_back(Ok(targets(&[reused])));
    let fates = fake.run(&targets(&[A])).expect("ran");
    assert_eq!(fates.get(&A), Some(&Fate::Left(Left::Changed)));
    assert!(fake.signals().is_empty(), "{:?}", fake.calls());
}

#[test]
fn a_start_time_changed_before_kill_sends_no_kill() {
    let fake = Fake {
        ignores_term: HashSet::from([700]),
        ..Fake::default()
    };
    let reused = key(A.pid, A.ticks + 1);
    let mut queue = fake.rechecks.borrow_mut();
    queue.push_back(Ok(targets(&[A])));
    queue.push_back(Ok(targets(&[reused])));
    drop(queue);
    let fates = fake.run(&targets(&[A])).expect("ran");
    assert_eq!(fates.get(&A), Some(&Fate::Left(Left::Changed)));
    assert_eq!(fake.signals(), [(700, Signal::Term)]);
}

#[test]
fn a_different_reason_now_signals_nothing() {
    let fake = Fake::default();
    let mut now = targets(&[A]);
    now.insert(
        A,
        Candidate {
            daemon: None,
            why: Why::Stray,
        },
    );
    fake.rechecks.borrow_mut().push_back(Ok(now));
    let fates = fake.run(&targets(&[A])).expect("ran");
    assert_eq!(fates.get(&A), Some(&Fate::Left(Left::Changed)));
    assert!(fake.signals().is_empty());
}

/// The re-check is the real classifier over a fresh listing: a process
/// whose owner changed, or whose pane opened again, is no longer junk.
#[test]
fn the_real_classifier_refuses_a_changed_owner_or_a_reopened_pane() {
    let world = World::new();
    let found = world.classify().expect("classified");
    assert!(!found.is_empty(), "the baseline is junk");
    let changes: [fn(&mut World); 2] = [
        |world| {
            world.junk().uid = Some(1001);
        },
        |world| world.open.push("w1:p9"),
    ];
    for change in changes {
        let mut now = World::new();
        change(&mut now);
        let fake = Fake::default();
        fake.rechecks.borrow_mut().push_back(now.classify());
        let fates = fake.run(&found).expect("ran");
        assert!(
            fates
                .values()
                .all(|fate| *fate == Fate::Left(Left::Changed)),
            "{fates:?}"
        );
        assert!(fake.signals().is_empty());
    }
}

#[test]
fn a_failed_re_check_signals_nothing() {
    let fake = Fake::default();
    fake.rechecks
        .borrow_mut()
        .push_back(Err(Error::OwnProcessUnlisted));
    let fates = fake.run(&targets(&[A])).expect("ran");
    assert_eq!(fates.get(&A), Some(&Fate::Left(Left::Unchecked)));
    assert!(fake.signals().is_empty());
}

#[test]
fn a_denied_term_failed() {
    let fake = Fake {
        denied: HashSet::from([700]),
        ..Fake::default()
    };
    let fates = fake.run(&targets(&[A])).expect("ran");
    assert_eq!(fates.get(&A), Some(&Fate::Failed));
    assert_eq!(fake.signals(), [(700, Signal::Term)]);
}

#[test]
fn a_process_gone_at_open_or_before_term_is_gone() {
    let b = key(800, 8000);
    let fake = Fake {
        gone_at_open: HashSet::from([700]),
        gone_at_term: HashSet::from([800]),
        ..Fake::default()
    };
    let fates = fake.run(&targets(&[A, b])).expect("ran");
    assert_eq!(fates.get(&A), Some(&Fate::Gone));
    assert_eq!(fates.get(&b), Some(&Fate::Gone));
    assert_eq!(fake.signals(), [(800, Signal::Term)]);
}

#[test]
fn a_failed_open_failed_and_is_never_signalled() {
    let fake = Fake {
        open_fails: HashSet::from([700]),
        ..Fake::default()
    };
    let fates = fake.run(&targets(&[A])).expect("ran");
    assert_eq!(fates.get(&A), Some(&Fate::Failed));
    assert!(fake.signals().is_empty());
}

/// Without pidfd nothing is signalled, not even targets opened before.
#[test]
fn no_pidfd_reports_unsupported_and_signals_nothing() {
    let fake = Fake {
        unsupported_at: Some(800),
        ..Fake::default()
    };
    let result = fake.run(&targets(&[A, key(800, 8000), key(900, 9000)]));
    assert!(matches!(result, Err(Error::Unsupported)), "{result:?}");
    assert!(fake.signals().is_empty());
    assert!(!fake.calls().contains(&Call::Recheck));
}

#[test]
fn cancelled_before_term_signals_nothing() {
    let fake = Fake::default();
    fake.cancelled.set(true);
    let fates = fake.run(&targets(&[A])).expect("ran");
    assert_eq!(fates.get(&A), Some(&Fate::Left(Left::Cancelled)));
    assert!(fake.signals().is_empty());
}

#[test]
fn cancelled_during_the_wait_sends_no_kill() {
    let b = key(800, 8000);
    let fake = Fake {
        cancel_at_wait: true,
        ignores_term: HashSet::from([800]),
        ..Fake::default()
    };
    let fates = fake.run(&targets(&[A, b])).expect("ran");
    assert_eq!(fates.get(&A), Some(&Fate::Stopped));
    assert_eq!(fates.get(&b), Some(&Fate::Left(Left::Cancelled)));
    assert_eq!(fake.signals(), [(700, Signal::Term), (800, Signal::Term)]);
    assert_eq!(waits(&fake.calls()), 1);
}

/// Oldest start first, whatever the pid: the parent (pid 900, started
/// first) is opened and signalled before its child (pid 300).
#[test]
fn one_batch_waits_once_and_goes_oldest_first() {
    let parent = key(900, 1000);
    let child = key(300, 2000);
    let fake = Fake::default();
    let fates = fake.run(&targets(&[child, parent])).expect("ran");
    assert!(fates.values().all(|fate| *fate == Fate::Stopped));
    assert_eq!(
        fake.calls(),
        [
            Call::Open(900),
            Call::Open(300),
            Call::Recheck,
            Call::Signal(900, Signal::Term),
            Call::Signal(300, Signal::Term),
            Call::Wait(vec![900, 300]),
        ]
    );
}

#[test]
fn every_pidfd_is_open_before_the_check_and_the_check_before_term() {
    let fake = Fake {
        ignores_term: HashSet::from([700]),
        ..Fake::default()
    };
    fake.run(&targets(&[A, key(800, 8000)])).expect("ran");
    let calls = fake.calls();
    let last_open = calls
        .iter()
        .rposition(|call| matches!(call, Call::Open(_)))
        .expect("opened");
    let first_check = calls
        .iter()
        .position(|call| *call == Call::Recheck)
        .expect("checked");
    let first_signal = calls
        .iter()
        .position(|call| matches!(call, Call::Signal(..)))
        .expect("signalled");
    assert!(
        last_open < first_check && first_check < first_signal,
        "{calls:?}"
    );
}

#[test]
fn past_the_cap_the_youngest_are_left() {
    let keys: Vec<ProcKey> = (0..MAX_PROCESSES + 3)
        .map(|index| {
            let pid = u32::try_from(1000 + index).expect("small");
            key(pid, 100_000 - u64::from(pid))
        })
        .collect();
    let fake = Fake::default();
    let fates = fake.run(&targets(&keys)).expect("ran");
    let opened = fake
        .calls()
        .iter()
        .filter(|call| matches!(call, Call::Open(_)))
        .count();
    assert_eq!(opened, MAX_PROCESSES);
    let mut by_age = keys.clone();
    by_age.sort_by_key(|key| key.ticks);
    for (index, key) in by_age.iter().enumerate() {
        let expected = if index < MAX_PROCESSES {
            Fate::Stopped
        } else {
            Fate::Left(Left::Cap)
        };
        assert_eq!(fates.get(key), Some(&expected), "{key:?}");
    }
}

#[test]
fn pid_0_pid_1_this_ofa_and_out_of_range_pids_are_never_opened() {
    let keys = [
        key(0, 1),
        key(1, 2),
        key(ME, 3),
        key(u32::try_from(i32::MAX).expect("fits") + 1, 4),
    ];
    let fake = Fake::default();
    let fates = fake.run(&targets(&keys)).expect("ran");
    assert!(fake.calls().is_empty(), "{:?}", fake.calls());
    for key in keys {
        assert_eq!(fates.get(&key), Some(&Fate::Left(Left::Protected)));
    }
}

#[test]
fn no_targets_does_nothing() {
    let fake = Fake::default();
    let fates = fake.run(&Candidates::new()).expect("ran");
    assert!(fates.is_empty());
    assert!(fake.calls().is_empty());
}
