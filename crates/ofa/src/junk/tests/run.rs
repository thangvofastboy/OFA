//! A run's order over fakes: the first look claims nothing, only what both
//! looks found alike is stopped, and the report counts what happened.
use crate::{
    cleanup::{Changed, DockerUnit, Reason},
    housekeeping::{JobResult, Outcome, run::Phase},
    junk::{
        Error,
        classify::{Candidate, Candidates, Why},
        docker::{JunkUnit, Skipped},
        facts::ProcKey,
        kinds::Kind,
        run::{Ended, Look, Report, SECOND_LOOK, Shown, Steps, Units, run_with},
        stop::{Fate, Fates, Left},
    },
};
use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, VecDeque},
    path::PathBuf,
    time::Duration,
};

const A: ProcKey = ProcKey {
    pid: 700,
    ticks: 7000,
};
const B: ProcKey = ProcKey {
    pid: 800,
    ticks: 8000,
};

fn closed_pane() -> Candidate {
    Candidate {
        daemon: None,
        why: Why::ClosedPane {
            kind: Kind::DevServer,
        },
    }
}

fn unit(root: &str, project: &str) -> JunkUnit {
    JunkUnit {
        root: PathBuf::from(root),
        unit: DockerUnit {
            containers: Vec::new(),
            project: Some(project.into()),
            working_dir: Some(root.into()),
        },
    }
}

fn look(keys: &[ProcKey], units: Vec<JunkUnit>) -> Look {
    let processes: Candidates = keys.iter().map(|key| (*key, closed_pane())).collect();
    let shown = keys
        .iter()
        .map(|key| {
            let shown = Shown {
                memory: 1000,
                name: format!("vite{}", key.pid),
            };
            (*key, shown)
        })
        .collect();
    let units = if units.is_empty() {
        Units::Off
    } else {
        Units::Found { capped: 0, units }
    };
    Look {
        processes,
        shown,
        units,
    }
}

#[derive(Default)]
struct Fake {
    claimed: Cell<bool>,
    claim_refused: bool,
    cancel_at_wait: bool,
    cancelled: Cell<bool>,
    fates: RefCell<Fates>,
    looks: RefCell<VecDeque<Result<Look, Error>>>,
    log: RefCell<Vec<String>>,
    stopped: RefCell<Vec<Candidates>>,
    units: RefCell<BTreeMap<String, Result<(), Reason>>>,
    waited: RefCell<Vec<Duration>>,
}

impl Fake {
    fn with(looks: [Look; 2]) -> Self {
        let fake = Self::default();
        fake.looks.borrow_mut().extend(looks.map(Ok));
        fake
    }

    fn run(&self) -> Ended {
        run_with(
            Steps {
                look: |second| {
                    self.log.borrow_mut().push(format!("look {second}"));
                    self.looks.borrow_mut().pop_front().expect("a look")
                },
                claim: || {
                    self.log.borrow_mut().push("claim".into());
                    self.claimed.set(!self.claim_refused);
                    !self.claim_refused
                },
                wait: |total| {
                    self.waited.borrow_mut().push(total);
                    if self.cancel_at_wait {
                        self.cancelled.set(true);
                    }
                    self.cancelled.get()
                },
                stop_processes: |targets: &Candidates| {
                    self.log.borrow_mut().push("stop processes".into());
                    self.stopped.borrow_mut().push(targets.clone());
                    let fates = self.fates.borrow();
                    Ok(targets
                        .keys()
                        .map(|key| (*key, fates.get(key).copied().unwrap_or(Fate::Stopped)))
                        .collect())
                },
                stop_unit: |unit: &JunkUnit| {
                    let name = unit.unit.project.clone().unwrap_or_default();
                    self.log.borrow_mut().push(format!("stop {name}"));
                    self.units.borrow_mut().remove(&name).unwrap_or(Ok(()))
                },
                phase: |phase| self.log.borrow_mut().push(format!("{phase:?}")),
            },
            || self.cancelled.get(),
        )
    }

    fn log(&self) -> Vec<String> {
        self.log.borrow().clone()
    }
}

fn report(ended: Ended) -> Report {
    match ended {
        Ended::Ran(report) => report,
        other => panic!("not a run: {other:?}"),
    }
}

#[test]
fn an_empty_first_look_claims_and_waits_for_nothing() {
    let fake = Fake::default();
    fake.looks.borrow_mut().push_back(Ok(Look::default()));
    assert!(matches!(fake.run(), Ended::Nothing));
    assert_eq!(fake.log(), ["look false"]);
    assert!(fake.waited.borrow().is_empty());
}

#[test]
fn a_claim_another_run_holds_ends_it_busy() {
    let fake = Fake {
        claim_refused: true,
        ..Fake::with([look(&[A], Vec::new()), Look::default()])
    };
    assert!(matches!(fake.run(), Ended::Busy));
    assert_eq!(fake.log(), ["look false", "claim"]);
}

#[test]
fn it_claims_waits_the_second_look_then_stops_what_both_found() {
    let fake = Fake::with([look(&[A, B], Vec::new()), look(&[A], Vec::new())]);
    let report = report(fake.run());
    assert_eq!(*fake.waited.borrow(), [SECOND_LOOK]);
    assert_eq!(
        fake.log(),
        [
            "look false",
            "claim",
            "look true",
            "Stopping",
            "stop processes"
        ]
    );
    let stopped = fake.stopped.borrow();
    assert_eq!(stopped[0].keys().copied().collect::<Vec<_>>(), [A]);
    assert_eq!(report.stopped, 1);
    assert_eq!(report.memory, 1000);
    assert_eq!(report.items, ["vite700 (closed pane)"]);
    assert_eq!(
        report.result(),
        JobResult::Processes {
            forced: 0,
            left: 0,
            memory: 1000,
            stopped: 1,
        }
    );
    assert_eq!(report.outcome(), Outcome::Done);
}

/// A reason that changed between the looks is not "alike".
#[test]
fn a_different_reason_in_the_second_look_is_not_stopped() {
    let mut second = look(&[A], Vec::new());
    second.processes.insert(
        A,
        Candidate {
            daemon: None,
            why: Why::Stray,
        },
    );
    let fake = Fake::with([look(&[A], Vec::new()), second]);
    let report = report(fake.run());
    assert!(fake.stopped.borrow().is_empty());
    assert!(report.is_empty(), "{report:?}");
}

#[test]
fn a_cancel_during_the_wait_stops_nothing_and_says_so() {
    let fake = Fake {
        cancel_at_wait: true,
        ..Fake::with([look(&[A], Vec::new()), look(&[A], Vec::new())])
    };
    let report = report(fake.run());
    assert!(report.cancelled);
    assert_eq!(report.outcome(), Outcome::Cancelled);
    assert!(!report.is_empty(), "a cancelled run is recorded");
    assert_eq!(fake.log(), ["look false", "claim"]);
}

#[test]
fn the_fates_count_forced_left_and_changed_apart() {
    let c = ProcKey {
        pid: 900,
        ticks: 9000,
    };
    let d = ProcKey {
        pid: 950,
        ticks: 9500,
    };
    let fake = Fake::with([
        look(&[A, B, c, d], Vec::new()),
        look(&[A, B, c, d], Vec::new()),
    ]);
    fake.fates.borrow_mut().extend([
        (A, Fate::Forced),
        (B, Fate::Failed),
        (c, Fate::Left(Left::Changed)),
        (d, Fate::Gone),
    ]);
    let report = report(fake.run());
    assert_eq!((report.stopped, report.forced, report.left), (0, 1, 1));
    assert_eq!(report.items, ["vite700 (closed pane)"]);
    assert_eq!(
        report.result(),
        JobResult::Processes {
            forced: 1,
            left: 1,
            memory: 1000,
            stopped: 1,
        }
    );
}

/// Every target changed or gone: nothing worth a record.
#[test]
fn a_run_whose_re_checks_left_nothing_is_empty() {
    let fake = Fake::with([look(&[A], Vec::new()), look(&[A], Vec::new())]);
    fake.fates.borrow_mut().insert(A, Fate::Left(Left::Changed));
    assert!(report(fake.run()).is_empty());
}

#[test]
fn only_units_both_looks_found_are_stopped_and_a_refusal_is_not_left() {
    let shop = unit("/home/me/shop", "shop");
    let blog = unit("/home/me/blog", "blog");
    let api = unit("/home/me/api", "api");
    let fake = Fake::with([
        look(&[], vec![shop.clone(), blog.clone(), api.clone()]),
        look(&[], vec![shop, api, unit("/home/me/new", "new")]),
    ]);
    fake.units.borrow_mut().extend([(
        "api".to_owned(),
        Err(Reason::Changed(Changed::NoLongerUnused)),
    )]);
    let report = report(fake.run());
    assert_eq!(fake.log()[3..], ["Stopping", "stop shop", "stop api"]);
    assert_eq!((report.units_stopped, report.units_left), (1, 0));
    assert_eq!(report.items, ["docker: shop"]);
}

#[test]
fn units_past_the_cap_or_failed_count_as_left() {
    let shop = unit("/home/me/shop", "shop");
    let mut second = look(&[], vec![shop.clone()]);
    second.units = Units::Found {
        capped: 2,
        units: vec![shop.clone()],
    };
    let fake = Fake::with([look(&[], vec![shop]), second]);
    fake.units
        .borrow_mut()
        .insert("shop".into(), Err(Reason::Cancelled));
    let report = report(fake.run());
    assert_eq!(report.units_left, 3);
    assert!(report.cancelled);
}

#[test]
fn a_skipped_docker_is_reported() {
    let mut second = look(&[A], Vec::new());
    second.units = Units::Skipped(Skipped::UnconnectedDaemon);
    let fake = Fake::with([look(&[A], Vec::new()), second]);
    assert_eq!(report(fake.run()).docker, Some(Skipped::UnconnectedDaemon));
}

#[test]
fn a_failed_look_fails_the_run() {
    let fake = Fake::default();
    fake.looks
        .borrow_mut()
        .push_back(Err(Error::OwnProcessUnlisted));
    assert!(matches!(
        fake.run(),
        Ended::Failed(Error::OwnProcessUnlisted)
    ));
    let fake = Fake::default();
    fake.looks
        .borrow_mut()
        .extend([Ok(look(&[A], Vec::new())), Err(Error::WindowsGone)]);
    assert!(matches!(fake.run(), Ended::Failed(Error::WindowsGone)));
    assert!(fake.stopped.borrow().is_empty());
    assert!(!fake.log().contains(&format!("{:?}", Phase::Stopping)));
}
