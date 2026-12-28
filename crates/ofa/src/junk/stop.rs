//! Stopping junk processes: one batch, oldest first so a parent goes before
//! the child it would respawn, SIGTERM, one wait, then SIGKILL for the ones
//! still running. Every signal goes through a pidfd opened before the
//! re-check, so a pid reused after that check can never be signalled, and
//! the whole listing is classified again right before each signal.
//!
//! The sequence is pure over `Ops`; `stop` gives it real pidfds on Linux.
use super::{
    Error,
    classify::{Candidate, Candidates},
    facts::ProcKey,
};
use std::{collections::BTreeMap, time::Duration};

pub(crate) const KILL_WAIT: Duration = Duration::from_secs(2);
pub(crate) const MAX_PROCESSES: usize = 50;
/// How long one wait step lasts; cancellation is checked between steps.
pub(crate) const POLL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Signal {
    Kill,
    Term,
}

/// Why opening or signalling a process did not work.
#[derive(Debug)]
pub(crate) enum Fault {
    Denied,
    Gone,
    Other(std::io::Error),
    /// No pidfd on this kernel (before 5.3).
    Unsupported,
}

/// What became of one target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fate {
    /// A signal was refused, or it outlived SIGKILL.
    Failed,
    /// It outlived SIGTERM and exited on SIGKILL.
    Forced,
    /// It had exited before it was signalled.
    Gone,
    Left(Left),
    /// It exited on SIGTERM.
    Stopped,
}

/// Why a target was left running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Left {
    Cancelled,
    /// Past `MAX_PROCESSES` this run.
    Cap,
    /// The fresh listing no longer finds it junk for the same reason.
    Changed,
    /// pid 0, pid 1, this OFA, or a pid no signal call can name.
    Protected,
    /// The fresh listing could not be classified.
    Unchecked,
}

pub(crate) type Fates = BTreeMap<ProcKey, Fate>;

/// The effects the sequence needs: open a handle on a pid, classify a
/// fresh listing, signal through a handle, and wait one step for exits
/// (one answer per handle, in order).
pub(crate) struct Ops<O, R, S, W> {
    pub(crate) open: O,
    pub(crate) recheck: R,
    pub(crate) signal: S,
    pub(crate) wait: W,
}

/// Targets still in the sequence, oldest first, each with its handle.
type Live<'a, H> = Vec<(ProcKey, &'a Candidate, H)>;

pub(crate) fn stop_with<H, O, R, S, W>(
    targets: &Candidates,
    me: u32,
    term: Duration,
    mut ops: Ops<O, R, S, W>,
    cancelled: impl Fn() -> bool,
) -> Result<Fates, Error>
where
    O: FnMut(i32) -> Result<H, Fault>,
    R: FnMut() -> Result<Candidates, Error>,
    S: FnMut(&H, Signal) -> Result<(), Fault>,
    W: FnMut(&[&H], Duration) -> Vec<bool>,
{
    let mut fates = Fates::new();
    let mut order: Vec<(ProcKey, &Candidate, i32)> = Vec::new();
    for (key, candidate) in targets {
        match i32::try_from(key.pid) {
            Ok(pid) if pid > 1 && key.pid != me => order.push((*key, candidate, pid)),
            _ => {
                fates.insert(*key, Fate::Left(Left::Protected));
            }
        }
    }
    order.sort_by_key(|(key, ..)| (key.ticks, key.pid));
    for (key, ..) in order.iter().skip(MAX_PROCESSES) {
        fates.insert(*key, Fate::Left(Left::Cap));
    }
    order.truncate(MAX_PROCESSES);
    if cancelled() {
        leave(
            &mut fates,
            order.iter().map(|(key, ..)| *key),
            Left::Cancelled,
        );
        return Ok(fates);
    }

    let mut live: Live<'_, H> = Vec::with_capacity(order.len());
    for (key, candidate, pid) in order {
        match (ops.open)(pid) {
            Ok(handle) => live.push((key, candidate, handle)),
            // Nothing is signalled without pidfds, not even what opened.
            Err(Fault::Unsupported) => return Err(Error::Unsupported),
            Err(Fault::Gone) => {
                fates.insert(key, Fate::Gone);
            }
            Err(fault) => {
                failed(&mut fates, key, &fault);
            }
        }
    }

    let live = checked(live, &mut ops.recheck, &cancelled, &mut fates);
    let live = signalled(
        live,
        Signal::Term,
        &mut ops.signal,
        &mut fates,
        Fate::Stopped,
    );
    let survivors = waited(
        live,
        &mut ops.wait,
        steps(term),
        &cancelled,
        &mut fates,
        Fate::Stopped,
    );

    let survivors = checked(survivors, &mut ops.recheck, &cancelled, &mut fates);
    let killed = signalled(
        survivors,
        Signal::Kill,
        &mut ops.signal,
        &mut fates,
        Fate::Stopped,
    );
    // SIGKILL is sent; cancelling now would only report less.
    let stuck = waited(
        killed,
        &mut ops.wait,
        steps(KILL_WAIT),
        &|| false,
        &mut fates,
        Fate::Forced,
    );
    leave_fate(&mut fates, stuck.iter().map(|(key, ..)| *key), Fate::Failed);
    Ok(fates)
}

/// Keeps the targets a fresh listing still finds junk for the same reason.
fn checked<'a, H>(
    live: Live<'a, H>,
    recheck: &mut impl FnMut() -> Result<Candidates, Error>,
    cancelled: &impl Fn() -> bool,
    fates: &mut Fates,
) -> Live<'a, H> {
    if live.is_empty() {
        return live;
    }
    if cancelled() {
        leave(fates, live.iter().map(|(key, ..)| *key), Left::Cancelled);
        return Vec::new();
    }
    let fresh = match recheck() {
        Ok(fresh) => fresh,
        Err(error) => {
            tracing::warn!(%error, "Junk processes were not checked again, so none is signalled");
            leave(fates, live.iter().map(|(key, ..)| *key), Left::Unchecked);
            return Vec::new();
        }
    };
    // A re-check that took long may meet a cancel; honour it before signalling.
    if cancelled() {
        leave(fates, live.iter().map(|(key, ..)| *key), Left::Cancelled);
        return Vec::new();
    }
    live.into_iter()
        .filter(|(key, candidate, _)| {
            let same = fresh.get(key) == Some(*candidate);
            if !same {
                fates.insert(*key, Fate::Left(Left::Changed));
            }
            same
        })
        .collect()
}

/// Signals each target in order and keeps the ones the signal reached.
/// One already gone counts as `exited`.
fn signalled<'a, H>(
    live: Live<'a, H>,
    signal: Signal,
    send: &mut impl FnMut(&H, Signal) -> Result<(), Fault>,
    fates: &mut Fates,
    exited: Fate,
) -> Live<'a, H> {
    live.into_iter()
        .filter(|(key, _, handle)| match send(handle, signal) {
            Ok(()) => true,
            Err(Fault::Gone) => {
                let gone = if signal == Signal::Term {
                    Fate::Gone
                } else {
                    exited
                };
                fates.insert(*key, gone);
                false
            }
            Err(fault) => {
                failed(fates, *key, &fault);
                false
            }
        })
        .collect()
}

/// Waits up to `steps` steps for the targets to exit, giving each that
/// does `exited`, and returns the rest. A cancel between steps leaves the
/// rest running.
fn waited<'a, H>(
    mut live: Live<'a, H>,
    wait: &mut impl FnMut(&[&H], Duration) -> Vec<bool>,
    steps: usize,
    cancelled: &impl Fn() -> bool,
    fates: &mut Fates,
    exited: Fate,
) -> Live<'a, H> {
    for _ in 0..steps {
        if live.is_empty() {
            break;
        }
        let handles: Vec<&H> = live.iter().map(|(.., handle)| handle).collect();
        let done = wait(&handles, POLL);
        drop(handles);
        let mut index = 0;
        live.retain(|(key, ..)| {
            let gone = done.get(index).copied().unwrap_or(false);
            index += 1;
            if gone {
                fates.insert(*key, exited);
            }
            !gone
        });
        if !live.is_empty() && cancelled() {
            leave(fates, live.iter().map(|(key, ..)| *key), Left::Cancelled);
            return Vec::new();
        }
    }
    live
}

fn steps(total: Duration) -> usize {
    usize::try_from(total.as_millis().div_ceil(POLL.as_millis())).unwrap_or(usize::MAX)
}

fn leave(fates: &mut Fates, keys: impl IntoIterator<Item = ProcKey>, why: Left) {
    leave_fate(fates, keys, Fate::Left(why));
}

fn leave_fate(fates: &mut Fates, keys: impl IntoIterator<Item = ProcKey>, fate: Fate) {
    for key in keys {
        fates.insert(key, fate);
    }
}

fn failed(fates: &mut Fates, key: ProcKey, fault: &Fault) {
    if let Fault::Other(error) = fault {
        tracing::warn!(%error, pid = key.pid, "Could not stop a junk process");
    }
    fates.insert(key, Fate::Failed);
}

/// The sequence through real pidfds.
#[cfg(target_os = "linux")]
pub(crate) fn stop(
    targets: &Candidates,
    me: u32,
    term: Duration,
    recheck: impl FnMut() -> Result<Candidates, Error>,
    cancelled: impl Fn() -> bool,
) -> Result<Fates, Error> {
    stop_with(
        targets,
        me,
        term,
        Ops {
            open: pidfd::open,
            recheck,
            signal: pidfd::signal,
            wait: pidfd::wait,
        },
        cancelled,
    )
}

#[cfg(target_os = "linux")]
mod pidfd {
    use super::{Fault, Signal};
    use rustix::{
        event::{PollFd, PollFlags, Timespec, poll},
        io::Errno,
        process::{Pid, PidfdFlags, pidfd_open, pidfd_send_signal},
    };
    use std::{os::fd::OwnedFd, time::Instant};

    fn fault(errno: Errno) -> Fault {
        match errno {
            Errno::SRCH => Fault::Gone,
            Errno::PERM => Fault::Denied,
            Errno::NOSYS => Fault::Unsupported,
            other => Fault::Other(other.into()),
        }
    }

    pub(super) fn open(pid: i32) -> Result<OwnedFd, Fault> {
        // `stop_with` passes only pids above 1.
        let pid = Pid::from_raw(pid).ok_or(Fault::Gone)?;
        pidfd_open(pid, PidfdFlags::empty()).map_err(fault)
    }

    pub(super) fn signal(pidfd: &OwnedFd, signal: Signal) -> Result<(), Fault> {
        let signal = match signal {
            Signal::Kill => rustix::process::Signal::KILL,
            Signal::Term => rustix::process::Signal::TERM,
        };
        pidfd_send_signal(pidfd, signal).map_err(fault)
    }

    /// Polls the pidfds for a whole step, or until every one has exited: a
    /// pidfd is readable once its process exits, reaped or not.
    pub(super) fn wait(pidfds: &[&OwnedFd], step: std::time::Duration) -> Vec<bool> {
        let deadline = Instant::now() + step;
        let mut exited = vec![false; pidfds.len()];
        loop {
            let mut fds: Vec<PollFd<'_>> = pidfds
                .iter()
                .map(|pidfd| PollFd::new(*pidfd, PollFlags::IN))
                .collect();
            let left = deadline.saturating_duration_since(Instant::now());
            let timeout = Timespec::try_from(left).unwrap_or(Timespec {
                tv_sec: 0,
                tv_nsec: 0,
            });
            match poll(&mut fds, Some(&timeout)) {
                Ok(_) | Err(Errno::INTR) => {}
                Err(error) => {
                    tracing::warn!(%error, "Could not wait for junk processes to exit");
                    return exited;
                }
            }
            for (done, fd) in exited.iter_mut().zip(&fds) {
                *done |= !fd.revents().is_empty();
            }
            if exited.iter().all(|done| *done) || Instant::now() >= deadline {
                return exited;
            }
        }
    }
}
