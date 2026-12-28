//! One junk clean up run, apart from any window. The first look is
//! read-only and claims nothing: most runs end there. Only when it found
//! something is the run claimed, then it waits [`SECOND_LOOK`], looks
//! again with the panes read afresh, and stops only what both looks found
//! alike. The effects come in as closures, so the order is tested without
//! processes, Docker or a window.
use super::{
    Error,
    classify::{Candidates, Why, classify, intersect},
    docker::{JunkUnit, Skipped},
    facts::{self, ProcFacts, ProcKey},
    kinds,
    panes::PaneSets,
    stop::{Fate, Fates, Left},
};
use crate::{
    cleanup::Reason,
    housekeeping::{JobResult, Outcome, run::Phase},
    processes::Identity,
};
use std::{collections::BTreeMap, time::Duration};

/// How long the run waits between its two looks.
pub(crate) const SECOND_LOOK: Duration = Duration::from_secs(60);
/// The longest name a record keeps.
const MAX_NAME: usize = 64;

/// What one look found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Look {
    pub(crate) processes: Candidates,
    /// What each process is called and holds, for the report.
    pub(crate) shown: BTreeMap<ProcKey, Shown>,
    pub(crate) units: Units,
}

impl Look {
    fn is_empty(&self) -> bool {
        self.processes.is_empty() && self.units.found().is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shown {
    pub(crate) memory: u64,
    pub(crate) name: String,
}

/// The junk units of a look.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Units {
    /// Docker is not part of this run: its scope is off, or no Docker
    /// runs here.
    #[default]
    Off,
    Skipped(Skipped),
    Found {
        capped: usize,
        units: Vec<JunkUnit>,
    },
}

impl Units {
    pub(super) fn found(&self) -> &[JunkUnit] {
        match self {
            Self::Found { units, .. } => units,
            Self::Off | Self::Skipped(_) => &[],
        }
    }
}

/// Lists this machine's processes and classifies them against `panes`.
/// Blocking: call it off the UI thread.
pub(crate) fn look_at_processes(
    panes: &PaneSets,
    me: Identity,
    now: u64,
) -> Result<(Vec<ProcFacts>, Look), Error> {
    let listed = facts::list()?;
    let processes = classify(&listed, panes, me, now)?;
    let shown = shown(&listed, &processes);
    Ok((
        listed,
        Look {
            processes,
            shown,
            units: Units::Off,
        },
    ))
}

fn shown(listed: &[ProcFacts], processes: &Candidates) -> BTreeMap<ProcKey, Shown> {
    listed
        .iter()
        .filter_map(|facts| {
            let key = facts.key()?;
            processes.contains_key(&key).then(|| {
                let name = facts.exe.as_deref().unwrap_or(&facts.name);
                let shown = Shown {
                    memory: facts.memory,
                    name: crate::notifications::safe_text(name, MAX_NAME),
                };
                (key, shown)
            })
        })
        .collect()
}

/// Whether every Herdr daemon of this user that the listing shows is one a
/// window is connected to: each pane socket a process names maps to a
/// connected daemon, and there are no more `herdr server` processes than
/// connected daemons. Otherwise a detached window's panes are invisible.
pub(crate) fn every_daemon_seen(listed: &[ProcFacts], panes: &PaneSets) -> bool {
    let servers = listed
        .iter()
        .filter(|facts| {
            kinds::is_herdr(&facts.names()) && facts.argv.get(1).is_some_and(|arg| arg == "server")
        })
        .count();
    servers <= panes.len()
        && listed
            .iter()
            .filter_map(|facts| facts.socket.as_deref())
            .all(|socket| panes.daemon(socket).is_some())
}

/// What a run did, as its record and toast tell it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Report {
    pub(crate) cancelled: bool,
    /// Why Docker was left alone, when it was.
    pub(crate) docker: Option<Skipped>,
    pub(crate) forced: usize,
    /// Names only, never command lines, environments or paths.
    pub(crate) items: Vec<String>,
    /// Processes and units that are still junk and still run: refused,
    /// failed, past a cap, cancelled or unchecked.
    pub(crate) left: usize,
    pub(crate) memory: u64,
    pub(crate) stopped: usize,
    pub(crate) units_left: usize,
    pub(crate) units_stopped: usize,
}

impl Report {
    /// A run that stopped nothing and left nothing: not worth a record.
    pub(crate) fn is_empty(&self) -> bool {
        !self.cancelled
            && self.stopped + self.forced + self.left + self.units_stopped + self.units_left == 0
    }

    pub(crate) fn outcome(&self) -> Outcome {
        if self.cancelled {
            Outcome::Cancelled
        } else {
            Outcome::Done
        }
    }

    pub(crate) fn result(&self) -> JobResult {
        JobResult::Processes {
            forced: self.forced,
            left: self.left + self.units_left,
            memory: self.memory,
            stopped: self.stopped + self.forced + self.units_stopped,
        }
    }
}

/// How a run ended.
#[derive(Debug)]
pub(crate) enum Ended {
    /// The first look found nothing; nothing was claimed.
    Nothing,
    /// Another run claimed first.
    Busy,
    /// A look failed before anything was stopped.
    Failed(Error),
    Ran(Report),
}

/// The run's effects.
pub(crate) struct Steps<L, C, W, P, U, F> {
    /// One look; `true` for the second, which reads the panes again.
    pub(crate) look: L,
    /// Claims the run; false when another holds the claim.
    pub(crate) claim: C,
    /// Waits, and says whether the run was cancelled meanwhile.
    pub(crate) wait: W,
    /// The stop sequence over the processes both looks found.
    pub(crate) stop_processes: P,
    /// Stops one unit after checking it again.
    pub(crate) stop_unit: U,
    pub(crate) phase: F,
}

pub(crate) fn run_with<L, C, W, P, U, F>(
    mut steps: Steps<L, C, W, P, U, F>,
    cancelled: impl Fn() -> bool,
) -> Ended
where
    L: FnMut(bool) -> Result<Look, Error>,
    C: FnOnce() -> bool,
    W: FnMut(Duration) -> bool,
    P: FnMut(&Candidates) -> Result<Fates, Error>,
    U: FnMut(&JunkUnit) -> Result<(), Reason>,
    F: Fn(Phase),
{
    let first = match (steps.look)(false) {
        Ok(first) if first.is_empty() => return Ended::Nothing,
        Ok(first) => first,
        Err(error) => return Ended::Failed(error),
    };
    if !(steps.claim)() {
        return Ended::Busy;
    }
    let mut report = Report::default();
    if (steps.wait)(SECOND_LOOK) || cancelled() {
        report.cancelled = true;
        return Ended::Ran(report);
    }
    let second = match (steps.look)(true) {
        Ok(second) => second,
        Err(error) => return Ended::Failed(error),
    };
    let processes = intersect(first.processes, &second.processes);
    let units: Vec<&JunkUnit> = second
        .units
        .found()
        .iter()
        .filter(|unit| first.units.found().contains(unit))
        .collect();
    report.docker = match (&first.units, &second.units) {
        (Units::Skipped(skipped), _) | (_, Units::Skipped(skipped)) => Some(*skipped),
        _ => None,
    };
    if let Units::Found { capped, .. } = second.units {
        report.units_left += capped;
    }
    (steps.phase)(Phase::Stopping);
    if !processes.is_empty() {
        match (steps.stop_processes)(&processes) {
            Ok(fates) => tally(&mut report, &fates, &processes, &second.shown),
            Err(error) => {
                tracing::warn!(%error, "Junk processes were not stopped");
                report.left += processes.len();
            }
        }
    }
    for (index, unit) in units.iter().enumerate() {
        if cancelled() {
            report.cancelled = true;
            report.units_left += units.len() - index;
            break;
        }
        match (steps.stop_unit)(unit) {
            Ok(()) => {
                report.units_stopped += 1;
                report.items.push(unit_item(unit));
            }
            Err(Reason::Changed(_)) => {}
            Err(Reason::Cancelled) => {
                report.cancelled = true;
                report.units_left += units.len() - index;
                break;
            }
            Err(reason) => {
                tracing::warn!(?reason, "A junk Docker unit was not stopped");
                report.units_left += 1;
            }
        }
    }
    if cancelled() {
        report.cancelled = true;
    }
    Ended::Ran(report)
}

fn tally(
    report: &mut Report,
    fates: &Fates,
    processes: &Candidates,
    shown: &BTreeMap<ProcKey, Shown>,
) {
    for (key, fate) in fates {
        let shown = shown.get(key);
        match fate {
            Fate::Stopped | Fate::Forced => {
                if *fate == Fate::Forced {
                    report.forced += 1;
                } else {
                    report.stopped += 1;
                }
                report.memory += shown.map_or(0, |shown| shown.memory);
                let why = processes.get(key).map(|candidate| candidate.why);
                report.items.push(process_item(shown, why));
            }
            Fate::Left(Left::Cancelled) => {
                report.cancelled = true;
                report.left += 1;
            }
            Fate::Failed | Fate::Left(Left::Cap | Left::Unchecked) => report.left += 1,
            Fate::Gone | Fate::Left(Left::Changed | Left::Protected) => {}
        }
        tracing::debug!(pid = key.pid, ?fate, "Junk process");
    }
}

fn process_item(shown: Option<&Shown>, why: Option<Why>) -> String {
    let name = shown.map_or("process", |shown| shown.name.as_str());
    match why {
        Some(Why::ClosedPane { .. }) => format!("{name} (closed pane)"),
        Some(Why::LeftByOfa | Why::Stray) => format!("{name} (left by OFA)"),
        None => name.to_owned(),
    }
}

fn unit_item(unit: &JunkUnit) -> String {
    format!("docker: {}", unit_name(unit))
}

/// A unit's Compose project, or its first container, bounded.
pub(super) fn unit_name(unit: &JunkUnit) -> String {
    let name = unit
        .unit
        .project
        .as_deref()
        .or_else(|| unit.unit.containers.first().map(|c| c.name.as_str()))
        .unwrap_or("unit");
    crate::notifications::safe_text(name, MAX_NAME)
}
