//! A junk run's blocking side, on its own thread: the listings, the wait,
//! the Docker calls and the stops. It reads the windows only through
//! `ask`, which hops to the UI thread and back with their panes.
use super::{
    Error,
    classify::classify,
    docker::{self, Facts as DockerFacts, JunkUnit, live_disk},
    facts::{self, ProcFacts},
    panes::PaneSets,
    run::{Ended, Look, Steps, Units, every_daemon_seen, look_at_processes, run_with},
    sample::{Sample, of_look},
    stop::stop,
};
use crate::{
    cleanup::{TaskWorktrees, local_docker_units, stop_docker_unit},
    housekeeping::run::{Phase, RunClaim},
    processes::Identity,
};
use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::{Duration, Instant},
};

/// What the UI thread reads of the windows for one look: no I/O.
#[derive(Clone, Debug, Default)]
pub(crate) struct Windows {
    /// Pane folders of every connected local window, as the snapshots
    /// give them.
    pub(crate) cwds: Vec<PathBuf>,
    pub(crate) panes: PaneSets,
}

/// What the run was started with.
pub(crate) struct Setup {
    /// Docker is part of the run: its scope is on and confirmed.
    pub(crate) docker: bool,
    pub(crate) keep: Vec<String>,
    pub(crate) me: Identity,
    pub(crate) term: Duration,
}

/// How often the wait between the looks looks for a cancel.
const WAIT_STEP: Duration = Duration::from_millis(250);

/// Runs a junk clean up: `first` is what the windows showed when it was
/// asked for, `ask` reads them again, and `claim` takes the run's claim,
/// which the caller then settles. Blocking.
pub(crate) fn run(
    setup: &Setup,
    first: Windows,
    ask: impl Fn() -> Option<Windows>,
    claim: impl FnOnce() -> Option<RunClaim>,
) -> (Ended, Option<RunClaim>) {
    let home = home();
    let docker_host = std::cell::RefCell::new(None::<String>);
    let held: std::cell::RefCell<Option<RunClaim>> = std::cell::RefCell::new(None);
    let cancelled = || {
        held.borrow()
            .as_ref()
            .is_some_and(RunClaim::cancel_requested)
    };
    let mut first = Some(first);
    let mut seen_cwds: Vec<PathBuf> = Vec::new();
    let look = |second: bool| -> Result<Look, Error> {
        let windows = match first.take() {
            Some(windows) if !second => windows,
            _ => ask().ok_or(Error::WindowsGone)?,
        };
        seen_cwds.extend(windows.cwds.iter().cloned());
        let (listed, mut look) = look_at_processes(&windows.panes, setup.me, now())?;
        if setup.docker {
            look.units = units(
                setup,
                home.as_deref(),
                &listed,
                &windows.panes,
                &seen_cwds,
                |host| {
                    *docker_host.borrow_mut() = Some(host);
                },
            );
        }
        Ok(look)
    };
    let steps = Steps {
        look,
        claim: || {
            let taken = claim();
            let ok = taken.is_some();
            *held.borrow_mut() = taken;
            ok
        },
        wait: |total: Duration| wait(total, &cancelled),
        stop_processes: |targets: &super::classify::Candidates| {
            stop(
                targets,
                setup.me.pid,
                setup.term,
                || {
                    let windows = ask().ok_or(Error::WindowsGone)?;
                    classify(&facts::list()?, &windows.panes, setup.me, now())
                },
                cancelled,
            )
        },
        stop_unit: |unit: &JunkUnit| {
            let Some(host) = docker_host.borrow().clone() else {
                return Err(crate::cleanup::Reason::Cancelled);
            };
            let flag = AtomicBool::new(cancelled());
            stop_docker_unit(
                &unit.unit,
                &host,
                OsStr::new("docker"),
                &flag,
                &mut |_| {},
                |fresh| {
                    let Some(windows) = ask() else {
                        return false;
                    };
                    let Ok(listed) = facts::list() else {
                        return false;
                    };
                    let cwds = resolved(&windows.cwds, home.as_deref());
                    facts_for(
                        setup,
                        home.as_deref(),
                        &listed,
                        &windows.panes,
                        &cwds,
                        |facts| docker::still_junk(fresh, &unit.root, facts, &live_disk()),
                    )
                },
            )
        },
        phase: |phase: Phase| {
            if let Some(claim) = held.borrow().as_ref() {
                claim.set_phase(phase);
            }
        },
    };
    let ended = run_with(steps, cancelled);
    (ended, held.into_inner())
}

/// One look for `ofa cleanup junk --list`: what a run's first look would
/// find in `windows`, never claimed or signalled. Blocking.
pub(crate) fn sample(setup: &Setup, windows: &Windows) -> Result<Sample, Error> {
    let now = now();
    let (listed, mut look) = look_at_processes(&windows.panes, setup.me, now)?;
    if setup.docker {
        let home = home();
        look.units = units(
            setup,
            home.as_deref(),
            &listed,
            &windows.panes,
            &windows.cwds,
            drop,
        );
    }
    Ok(of_look(&listed, &look, now))
}

/// `$HOME` with links resolved, when it is absolute.
fn home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|home| home.is_absolute())
        .map(|home| std::fs::canonicalize(&home).unwrap_or(home))
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

/// Waits `total`, and says whether the run was cancelled meanwhile.
fn wait(total: Duration, cancelled: &impl Fn() -> bool) -> bool {
    let until = Instant::now() + total;
    while Instant::now() < until {
        if cancelled() {
            return true;
        }
        std::thread::sleep(WAIT_STEP.min(until.saturating_duration_since(Instant::now())));
    }
    cancelled()
}

/// The junk units of one look, with the host Docker listed them at.
fn units(
    setup: &Setup,
    home: Option<&Path>,
    listed: &[ProcFacts],
    panes: &PaneSets,
    cwds: &[PathBuf],
    host: impl FnOnce(String),
) -> Units {
    let Some(home) = home else {
        return Units::Off;
    };
    let Some((at, units)) = local_docker_units() else {
        return Units::Off;
    };
    host(at);
    let cwds = resolved(cwds, Some(home));
    facts_for(
        setup,
        Some(home),
        listed,
        panes,
        &cwds,
        |facts| match docker::find(&units, facts, &live_disk()) {
            Ok(found) => Units::Found {
                capped: found.capped,
                units: found.units,
            },
            Err(skipped) => Units::Skipped(skipped),
        },
    )
}

/// Calls `with` on the Docker facts of a listing; without `home` the
/// facts say no daemon was seen, which keeps everything.
fn facts_for<T>(
    setup: &Setup,
    home: Option<&Path>,
    listed: &[ProcFacts],
    panes: &PaneSets,
    cwds: &[PathBuf],
    with: impl FnOnce(&DockerFacts<'_>) -> T,
) -> T {
    let tasks = crate::ledger::path()
        .map(|ledger| TaskWorktrees::read(&ledger, home).active)
        .unwrap_or_default();
    let fallback = PathBuf::from("/");
    let facts = DockerFacts {
        daemons_seen: home.is_some() && every_daemon_seen(listed, panes),
        home: home.unwrap_or(&fallback),
        keep: &setup.keep,
        now: chrono::Utc::now(),
        panes: cwds,
        tasks: &tasks,
    };
    with(&facts)
}

/// Pane folders with links resolved, as a unit's root is: only one under
/// `home` is read from the disk.
fn resolved(cwds: &[PathBuf], home: Option<&Path>) -> Vec<PathBuf> {
    cwds.iter()
        .map(|cwd| match home {
            Some(home) if cwd.starts_with(home) => {
                std::fs::canonicalize(cwd).unwrap_or_else(|_| cwd.clone())
            }
            _ => cwd.clone(),
        })
        .collect()
}
