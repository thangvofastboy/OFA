//! Stopping a running unit the scan offered, after checking it again: the
//! same containers still run with the same start times, nothing now
//! excludes them, and every reason the row showed still holds. Each
//! container is stopped by id with a plain `docker container stop`,
//! newest first, so an app stops before its database. Nothing is removed.

use super::{Changed, Error as RemoveError, Reason, local::Command, local::run};
use crate::cleanup::{
    Error as ScanError,
    docker::{
        listing,
        running::{
            INSPECT_BATCH, Paths, RunningUnit, Unit, awake_ms, complete, inspect_args,
            parse_inspect, parse_listing, recheck_args, still_offered,
        },
    },
};
use chrono::{DateTime, Utc};
use std::{
    collections::{HashMap, HashSet},
    ffi::OsStr,
    sync::atomic::{AtomicBool, Ordering},
};

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A stop failed or was cancelled partway; `stopped` went before it.
    /// The next scan shows those as stopped and the rest as a smaller unit.
    #[error("Stopped {stopped} of {total} containers")]
    Partial {
        stopped: usize,
        total: usize,
        /// `None` when cancelled.
        #[source]
        source: Option<Box<ScanError>>,
    },
}

/// Stops `unit` at `host`, which the caller pinned, on this machine now.
pub(in crate::cleanup) fn stop(
    unit: &RunningUnit,
    host: &str,
    docker: &OsStr,
    cancelled: &AtomicBool,
    running: &mut impl FnMut(Option<String>),
) -> Result<(), Reason> {
    let paths = Paths::live();
    let check = Check::live(docker, &paths);
    stop_with(unit, host, check, cancelled, running)
}

/// What the re-check reads, given so a test can fake it.
#[derive(Clone, Copy, Debug)]
pub(in crate::cleanup) struct Check<'a> {
    /// Awake time now, in milliseconds.
    pub(in crate::cleanup) awake: Option<u64>,
    pub(in crate::cleanup) docker: &'a OsStr,
    pub(in crate::cleanup) now: DateTime<Utc>,
    pub(in crate::cleanup) paths: &'a Paths,
}

impl<'a> Check<'a> {
    fn live(docker: &'a OsStr, paths: &'a Paths) -> Self {
        Self {
            awake: awake_ms(),
            docker,
            now: Utc::now(),
            paths,
        }
    }
}

/// [`stop`] with `check`.
pub(in crate::cleanup) fn stop_with(
    unit: &RunningUnit,
    host: &str,
    check: Check<'_>,
    cancelled: &AtomicBool,
    running: &mut impl FnMut(Option<String>),
) -> Result<(), Reason> {
    stop_checked_with(&unit.unit, host, check, cancelled, running, |fresh| {
        still_offered(unit, fresh, check.paths, check.now, check.awake)
    })
}

/// Stops `unit` at `host` on this machine now, once Docker shows the same
/// containers, each running since the same moment, and `still` holds for
/// them as they are now. Junk clean up passes its own `still`; the
/// drawer's is [`still_offered`].
#[expect(dead_code, reason = "J4.T9 stops junk units through it")]
pub(crate) fn stop_checked(
    unit: &Unit,
    host: &str,
    docker: &OsStr,
    cancelled: &AtomicBool,
    running: &mut impl FnMut(Option<String>),
    still: impl FnOnce(&Unit) -> bool,
) -> Result<(), Reason> {
    let paths = Paths::live();
    let check = Check::live(docker, &paths);
    stop_checked_with(unit, host, check, cancelled, running, still)
}

/// [`stop_checked`] with `check`.
pub(in crate::cleanup) fn stop_checked_with(
    unit: &Unit,
    host: &str,
    check: Check<'_>,
    cancelled: &AtomicBool,
    running: &mut impl FnMut(Option<String>),
    still: impl FnOnce(&Unit) -> bool,
) -> Result<(), Reason> {
    let fresh = recheck(unit, host, check)?;
    if !still(&fresh) {
        return Err(Reason::Changed(Changed::NoLongerUnused));
    }
    let mut order: Vec<_> = fresh.containers.iter().collect();
    order.sort_by_key(|container| std::cmp::Reverse(container.started_at));
    let total = order.len();
    for (stopped, container) in order.into_iter().enumerate() {
        let partial = |source| {
            Reason::Failed(RemoveError::Stop(Error::Partial {
                stopped,
                total,
                source,
            }))
        };
        if cancelled.load(Ordering::Relaxed) {
            return Err(if stopped == 0 {
                Reason::Cancelled
            } else {
                partial(None)
            });
        }
        run(
            "docker",
            check.docker,
            &Command::ContainerStop.args(host, &container.id),
            &[("LC_ALL", "C")],
            "stop a container",
            running,
        )
        .map_err(|error| partial(Some(Box::new(error))))?;
    }
    Ok(())
}

/// `unit` as Docker shows it now, refused unless it holds exactly the same
/// containers, each still running since the same moment. Paused and
/// restarting members still count as there.
fn recheck(unit: &Unit, host: &str, check: Check<'_>) -> Result<Unit, Reason> {
    let failed = |error| Reason::Failed(RemoveError::Check(Box::new(error)));
    let operation = "list a running unit again";
    let stdout = listing(check.docker, &recheck_args(host, unit), operation).map_err(failed)?;
    let listed = parse_listing(&stdout).ok_or_else(|| {
        failed(ScanError::Output {
            program: "docker",
            operation,
        })
    })?;
    let was: HashSet<&str> = unit.containers.iter().map(|c| c.id.as_str()).collect();
    let now: HashSet<&str> = listed.iter().map(|listed| listed.id.as_str()).collect();
    if !was.is_subset(&now) {
        return Err(Reason::Changed(Changed::NoLongerRunning));
    }
    if now != was {
        return Err(Reason::Changed(Changed::NoLongerUnused));
    }
    let ids: Vec<String> = listed.iter().map(|listed| listed.id.clone()).collect();
    let mut states = HashMap::new();
    for batch in ids.chunks(INSPECT_BATCH) {
        match listing(
            check.docker,
            &inspect_args(host, batch),
            "inspect a running unit again",
        ) {
            Ok(stdout) => states.extend(parse_inspect(&stdout)),
            Err(ScanError::Failed { details, .. }) if details.contains("No such container") => {
                return Err(Reason::Changed(Changed::NoLongerRunning));
            }
            Err(error) => return Err(failed(error)),
        }
    }
    // One unit with every member inspected, each started when the scan saw.
    let mut units = complete(&listed, &states).into_iter();
    let (Some(fresh), None) = (units.next(), units.next()) else {
        return Err(Reason::Changed(Changed::NoLongerRunning));
    };
    let same = fresh.containers.len() == unit.containers.len()
        && fresh.containers.iter().all(|now| {
            unit.containers
                .iter()
                .any(|then| then.id == now.id && then.started_at == now.started_at)
        });
    if !same {
        return Err(Reason::Changed(Changed::NoLongerRunning));
    }
    Ok(fresh)
}

#[cfg(test)]
mod tests;
