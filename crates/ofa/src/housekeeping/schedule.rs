//! Scheduled clean ups: when one is due, and the check the app's loop runs.
//!
//! The loop ([`install`], normal launches only) wakes every [`TICK`], which
//! looks only at memory: records waiting to be written are drained
//! ([`drain_with`]), and nothing touches the disk otherwise. Every
//! [`CHECK_EVERY`] it gathers what the windows show on the UI thread and
//! runs [`check_at`] on
//! the background executor: it disarms a scope whose flag is off
//! (`follow_config`), writes the waiting records, then asks whether the
//! files job is due. A due job meets the guards; one that fails them is
//! skipped with its reason in `last_skip` and tries again at the next
//! check, its stamp untouched. A quiet check writes nothing.
//!
//! [`begin_at`] starts a due job: under the run lock it checks due again
//! and stamps `last_attempt`, holding the lock until the run's record is
//! written. Nothing is ever deleted unless the schedule scope is active:
//! on in the config and armed in the consent record.
//!
//! The junk process job ([`junk`]) is checked after the files job in the
//! same check; at most one of them begins per check.
pub(crate) mod junk;

pub(crate) use junk::JunkCheck;
use junk::{begun, check_junk_at, holding};

use super::{
    JobKind, Record,
    devices::Round,
    lock::{RunLock, try_run_lock},
    run,
    state::{Read, Skip, SkipReason, read_at, update_at, update_if_at},
};
use crate::config::{AutoScopes, Cleanup, JunkScopes};
use chrono::{DateTime, Utc};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// How long after launch the first scheduled run may start.
pub(crate) const STARTUP_GRACE: Duration = Duration::from_secs(10 * 60);
/// How often the loop checks whether a job is due.
pub(crate) const CHECK_EVERY: Duration = Duration::from_secs(15 * 60);
/// How often the loop wakes to look for records waiting to be written.
const TICK: Duration = Duration::from_secs(30);
/// How far ahead a stamp may be before it is taken for a clock set back.
const FUTURE_SLACK: chrono::Duration = chrono::Duration::days(1);

/// When a job runs next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Due {
    // keep-sorted start
    /// Not before the startup grace ends, at this time.
    Grace(DateTime<Utc>),
    /// At this time, one interval after the last attempt.
    NotYet(DateTime<Utc>),
    Now,
    /// No interval: the schedule is off or not confirmed.
    Off,
    // keep-sorted end
}

/// When a job last attempted at `last_attempt` runs again at `now`, every
/// `every` (None: off), in an app that has run for `since_launch` on the
/// monotonic clock, so a wall clock set back or forward does not move the
/// startup grace. Missed intervals give one run, never a catch-up; a stamp
/// more than a day ahead, a clock set back, counts as due.
pub(crate) fn due(
    now: DateTime<Utc>,
    last_attempt: Option<DateTime<Utc>>,
    every: Option<chrono::Duration>,
    since_launch: Duration,
) -> Due {
    let Some(every) = every else {
        return Due::Off;
    };
    if let Some(left) = STARTUP_GRACE
        .checked_sub(since_launch)
        .filter(|left| !left.is_zero())
    {
        let left = chrono::Duration::from_std(left).unwrap_or(chrono::Duration::MAX);
        return Due::Grace(now + left);
    }
    match last_attempt {
        None => Due::Now,
        Some(last) if last > now + FUTURE_SLACK => Due::Now,
        Some(last) if now >= last + every => Due::Now,
        Some(last) => Due::NotYet(last + every),
    }
}

/// What the windows show that may keep a due job from running.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Facts {
    /// A clean up holds the run or a scan.
    pub(crate) busy: bool,
    /// A clean up waits out its countdown in some window.
    pub(crate) countdown: bool,
    /// A clean up drawer shows in some window.
    pub(crate) drawer_open: bool,
    /// Some window is on this machine's verified daemon.
    pub(crate) local_peer: bool,
}

impl Facts {
    /// What `self` and `other` show together.
    pub(crate) fn and(self, other: Self) -> Self {
        Self {
            busy: self.busy || other.busy,
            countdown: self.countdown || other.countdown,
            drawer_open: self.drawer_open || other.drawer_open,
            local_peer: self.local_peer || other.local_peer,
        }
    }

    /// The first guard that keeps a due job from running.
    fn guard(self, on_battery: Option<bool>) -> Option<SkipReason> {
        if self.busy {
            Some(SkipReason::Busy)
        } else if self.countdown {
            Some(SkipReason::Countdown)
        } else if self.drawer_open {
            Some(SkipReason::DrawerOpen)
        } else if !self.local_peer {
            Some(SkipReason::NoLocalPeer)
        } else if on_battery == Some(true) {
            // No reading counts as mains.
            Some(SkipReason::OnBattery)
        } else {
            None
        }
    }
}

/// One check of the schedule, with every input it decides on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Check {
    /// `[cleanup] auto_every_hours`; 0 is off.
    pub(crate) every_hours: u64,
    pub(crate) facts: Facts,
    /// The junk process job's settings and this machine's facts.
    pub(crate) junk: JunkCheck,
    pub(crate) now: DateTime<Utc>,
    /// The effective config's automatic scopes.
    pub(crate) scopes: AutoScopes,
    /// How long the app has run, on the monotonic clock.
    pub(crate) since_launch: Duration,
}

impl Check {
    /// When the files job of `read` runs next.
    fn due(&self, read: &Read) -> Due {
        files_due(
            read,
            self.scopes,
            self.every_hours,
            self.now,
            self.since_launch,
        )
    }
}

/// When the files job of `read` runs next under the effective `scopes`
/// and `every_hours`: off unless the schedule scope is on and armed.
pub(crate) fn files_due(
    read: &Read,
    scopes: AutoScopes,
    every_hours: u64,
    now: DateTime<Utc>,
    since_launch: Duration,
) -> Due {
    let active = read.state.active(scopes).schedule;
    let every = i64::try_from(every_hours)
        .ok()
        .filter(|hours| *hours > 0)
        .and_then(chrono::Duration::try_hours)
        .filter(|_| active);
    due(now, read.state.jobs.files.last_attempt, every, since_launch)
}

/// When the loop started, for the startup grace others report.
static LAUNCHED: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();

/// How long the loop has run; with no loop, its grace is long over.
pub(crate) fn since_launch() -> Duration {
    LAUNCHED.get().map_or(Duration::MAX, Instant::elapsed)
}

/// What a check found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Checked {
    // keep-sorted start
    /// Due, and nothing in its way: [`begin_at`] starts it.
    Due,
    Off,
    Skipped(SkipReason),
    /// Runs at this time, at the earliest.
    Waiting(DateTime<Utc>),
    // keep-sorted end
}

/// The loop's check of the state file at `path`: disarms what the config
/// turned off and writes `pending` records, writing only when either
/// changes anything; then whether the files job is due and, if so, whether
/// a guard or `battery`, read only then, keeps it. A skip is recorded when
/// its reason is new. Records a failed write leaves wait for the next
/// check, unless another OFA version's file refuses them. Blocking.
pub(crate) fn check_at(
    path: &Path,
    check: &Check,
    pending: Vec<Record>,
    battery: impl FnOnce() -> Option<bool>,
) -> crate::Result<Checked> {
    let read = write_changes(path, Some((check.scopes, check.junk.scopes)), pending)?;
    match check.due(&read) {
        Due::Off => return Ok(Checked::Off),
        Due::Grace(at) | Due::NotYet(at) => return Ok(Checked::Waiting(at)),
        Due::Now => {}
    }
    let Some(reason) = check.facts.guard(battery()) else {
        return Ok(Checked::Due);
    };
    record_skip(path, &read, JobKind::Files, reason, check.now)?;
    Ok(Checked::Skipped(reason))
}

/// Writes `pending` records without looking at the config, for a check
/// with no window to read it from. Blocking.
pub(crate) fn drain_at(path: &Path, pending: Vec<Record>) -> crate::Result<()> {
    write_changes(path, None, pending).map(drop)
}

/// Disarms every file and junk scope `files` and `junk` turn off, writing
/// only when that changes anything, checked again under the lock. Returns
/// whether it did. Blocking.
pub(crate) fn follow_at(path: &Path, files: AutoScopes, junk: JunkScopes) -> crate::Result<bool> {
    let read = read_at(path);
    if !read.state.clone().follow_cleanup(files, junk) {
        return Ok(false);
    }
    update_if_at(path, |state| {
        let changed = state.follow_cleanup(files, junk);
        (changed, changed)
    })
}

/// [`follow_at`] with the state file at `path` and the scopes `config`
/// reads now, when the work runs: a hook queued before a confirm must not
/// disarm it with the scopes of the config before. A config that cannot
/// be read disarms nothing. Blocking.
pub(crate) fn follow_with(
    path: impl FnOnce() -> crate::Result<PathBuf>,
    config: impl FnOnce() -> crate::Result<(AutoScopes, JunkScopes)>,
) -> crate::Result<bool> {
    let path = path()?;
    let (files, junk) = config()?;
    follow_at(&path, files, junk)
}

/// The state at `path` after disarming what `scopes` turns off and adding
/// `pending`, written only when either changes it.
fn write_changes(
    path: &Path,
    scopes: Option<(AutoScopes, JunkScopes)>,
    pending: Vec<Record>,
) -> crate::Result<Read> {
    let read = read_at(path);
    let disarms =
        scopes.is_some_and(|(files, junk)| read.state.clone().follow_cleanup(files, junk));
    if !disarms && pending.is_empty() {
        return Ok(read);
    }
    let written = update_if_at(path, |state| {
        // Under the lock the disarm may have been written already.
        let disarmed = scopes.is_some_and(|(files, junk)| state.follow_cleanup(files, junk));
        for record in &pending {
            state.push_record(record.clone());
        }
        (state.clone(), disarmed || !pending.is_empty())
    });
    match written {
        Ok(state) => Ok(Read {
            found: super::state::Found::Ok,
            state,
        }),
        Err(error) => {
            if matches!(
                error,
                crate::Error::Housekeeping(super::Error::OtherVersion)
            ) {
                tracing::warn!(
                    records = pending.len(),
                    "Housekeeping records dropped: another OFA version wrote the state"
                );
            } else {
                run::requeue(pending);
            }
            Err(error)
        }
    }
}

/// Records `reason` as the last skip of `kind`'s job, unless `read`
/// already says so.
fn record_skip(
    path: &Path,
    read: &Read,
    kind: JobKind,
    reason: SkipReason,
    now: DateTime<Utc>,
) -> crate::Result<()> {
    let stamps = read.state.jobs.get(kind);
    // A streak of the same reason keeps the time it began, until an attempt
    // after it ends the streak.
    let same_streak = stamps.last_skip.is_some_and(|skip| {
        skip.reason == reason && stamps.last_attempt.is_none_or(|attempt| attempt <= skip.at)
    });
    if same_streak {
        return Ok(());
    }
    tracing::info!(?kind, ?reason, "Scheduled clean up skipped");
    update_at(path, |state| {
        state.jobs.get_mut(kind).last_skip = Some(Skip { at: now, reason });
    })
}

/// A due job begun: the run lock is held and due was checked again under
/// it. Its attempt is stamped once a window takes the run
/// ([`started_at`]); this drops after the run's record is written.
#[derive(Debug)]
pub(crate) struct Ready {
    pub(crate) at: DateTime<Utc>,
    /// The job goes on to the SSH devices once its run on this machine
    /// ended: the files job, with `ssh` on and armed when it began.
    pub(crate) devices: bool,
    /// Which job began.
    pub(crate) kind: JobKind,
    _lock: RunLock,
}

/// What starting a due job found.
#[derive(Debug)]
pub(crate) enum Begun {
    // keep-sorted start
    /// No longer due: another process ran it, or it was turned off.
    NotDue,
    Ready(Ready),
    Skipped(SkipReason),
    // keep-sorted end
}

/// Begins the files job [`check_at`] found due: takes the run lock and
/// checks due again under it. Another process holding the lock is a skip.
/// Nothing is stamped yet: while the lock is held no other process can
/// begin, so stamping once a window took the run stays race-free and a run
/// no window took loses no interval. Blocking.
pub(crate) fn begin_at(path: &Path, check: &Check) -> crate::Result<Begun> {
    begin_kind_at(path, check, JobKind::Files)
}

/// [`begin_at`] for the job of `kind`.
fn begin_kind_at(path: &Path, check: &Check, kind: JobKind) -> crate::Result<Begun> {
    let Some(lock) = try_run_lock(path)? else {
        record_skip(
            path,
            &read_at(path),
            kind,
            SkipReason::OtherProcess,
            check.now,
        )?;
        return Ok(Begun::Skipped(SkipReason::OtherProcess));
    };
    let read = read_at(path);
    if check.due_of(kind, &read) != Due::Now {
        return Ok(Begun::NotDue);
    }
    // Only the files job goes on to SSH devices; junk processes never do.
    let devices = match kind {
        JobKind::Files => read.state.active(check.scopes).ssh,
        JobKind::Processes => false,
    };
    tracing::info!(at = %check.now, ?kind, devices, "Scheduled clean up begins");
    Ok(Begun::Ready(Ready {
        at: check.now,
        devices,
        kind,
        _lock: lock,
    }))
}

/// What a window answered the run `ready` began: stamps `last_attempt`
/// when one took it, else records why none did as the last skip, leaving
/// the interval as it was. Blocking.
pub(crate) fn started_at(
    path: &Path,
    ready: &Ready,
    started: Result<(), SkipReason>,
) -> crate::Result<()> {
    match started {
        Ok(()) => update_if_at(path, |state| {
            state.jobs.get_mut(ready.kind).last_attempt = Some(ready.at);
            ((), true)
        }),
        Err(reason) => record_skip(path, &read_at(path), ready.kind, reason, ready.at),
    }
}

/// How often a lock held for a run outside the loop looks whether it ended:
/// a check is one uncontended mutex, so the lock goes soon after the run.
const HOLD_POLL: Duration = Duration::from_millis(250);

/// Stamps the `last_attempt` of `kind`'s job at `at`, for a run started
/// outside the loop, such as a phone's run now. Blocking.
pub(crate) fn attempted_at(path: &Path, kind: JobKind, at: DateTime<Utc>) -> crate::Result<()> {
    update_if_at(path, |state| {
        state.jobs.get_mut(kind).last_attempt = Some(at);
        ((), true)
    })
}

/// Stamps the `last_finished` of `kind`'s job at `at`. Blocking.
pub(crate) fn finished_at(path: &Path, kind: JobKind, at: DateTime<Utc>) -> crate::Result<()> {
    update_if_at(path, |state| {
        state.jobs.get_mut(kind).last_finished = Some(at);
        ((), true)
    })
}

/// Keeps `lock`, the run lock a run started outside the loop took, until
/// that run has ended and the records it left are written, so no other OFA
/// begins one meanwhile. `started` (blocking, on the holder's thread) says
/// whether the run began at all; one that did not lets the lock go at once.
/// A thread that cannot start lets the lock go at once.
pub(crate) fn hold_until_ended(lock: RunLock, started: impl FnOnce() -> bool + Send + 'static) {
    let drain = || {
        if let Err(error) = drain_with(super::state::path) {
            tracing::warn!(%error, "Housekeeping records not written");
        }
    };
    if let Err(error) = hold_with(lock, started, run_ended, HOLD_POLL, drain) {
        tracing::warn!(%error, "Clean up run lock let go early");
    }
}

/// [`hold_until_ended`] with what it waits on: once `started` says a run
/// began, `ended` is polled every `poll` and `after` runs when it holds,
/// before the lock goes.
pub(super) fn hold_with(
    lock: RunLock,
    started: impl FnOnce() -> bool + Send + 'static,
    ended: impl Fn() -> bool + Send + 'static,
    poll: Duration,
    after: impl FnOnce() + Send + 'static,
) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .name("ofa-cleanup-lock".into())
        .spawn(move || {
            if started() {
                while !ended() {
                    std::thread::sleep(poll);
                }
                after();
            }
            drop(lock);
        })
}

/// Whether no clean up runs in this process any more.
fn run_ended() -> bool {
    ended(crate::window::cleanup_scan_running() || junk_running())
}

#[cfg(target_os = "linux")]
fn junk_running() -> bool {
    crate::window::junk_running()
}

#[cfg(not(target_os = "linux"))]
fn junk_running() -> bool {
    false
}

/// Starts the due junk run; another platform never has one due.
fn start_junk(cx: &mut gpui::AsyncApp) -> Result<(), SkipReason> {
    #[cfg(target_os = "linux")]
    return cx.update(|cx| crate::window::start_junk_run(super::Trigger::Schedule, cx));
    #[cfg(not(target_os = "linux"))]
    {
        let _ = cx;
        Err(SkipReason::Unsupported)
    }
}

/// Whether no run holds the claim and, by `scanning`, no scan or removal
/// thread is still at work, as one is when its window closed mid-removal.
pub(crate) fn ended(scanning: bool) -> bool {
    run::active().is_none() && !scanning
}

/// Starts the loop; normal launches only. Each check reads the state file,
/// the lock and the battery on the background executor.
pub(crate) fn install(cx: &mut gpui::App) {
    let launched = *LAUNCHED.get_or_init(Instant::now);
    cx.spawn(async move |cx: &mut gpui::AsyncApp| {
        let executor = cx.background_executor().clone();
        let mut last_check: Option<Instant> = None;
        // The run this loop started holds the run lock until it settles
        // and its record is written.
        let mut running: Option<Ready> = None;
        // The SSH devices the running job goes on to, while it does.
        let mut devices: Option<Round> = None;
        loop {
            executor.timer(TICK).await;
            let mut finished = running.is_some() && run_ended();
            // A device's run holds the job's lock as its run here did.
            if finished && let Some(round) = &mut devices {
                if cx.update(|cx| crate::window::start_next_scheduled_device(round, cx)) {
                    finished = false;
                } else {
                    devices = None;
                }
            }
            let full = last_check.is_none_or(|at| at.elapsed() >= CHECK_EVERY);
            if !full {
                if finished || run::has_pending() {
                    let drained = executor
                        .spawn(async move { drain_with(super::state::path) })
                        .await;
                    if let Err(error) = drained {
                        tracing::warn!(%error, "Housekeeping records not written");
                    }
                }
                // The run is over and its record was written, or stays
                // queued after a failed write: its lock goes.
                if finished {
                    running = None;
                }
                continue;
            }
            let facts = holding(cx.update(gather), running.is_some());
            let since_launch = launched.elapsed();
            let polled = executor
                .spawn(async move { check_now(facts, since_launch) })
                .await;
            last_check = Some(Instant::now());
            // The run is over and the check above tried to write its record
            // (a failed write keeps it queued for the next check): its lock
            // goes.
            if finished {
                running = None;
            }
            match polled {
                Ok(Polled {
                    ready: Some(ready), ..
                }) if ready.kind == JobKind::Processes => {
                    let started = start_junk(cx);
                    match &started {
                        Ok(()) => tracing::info!(at = %ready.at, "Junk clean up started"),
                        Err(reason) => tracing::info!(?reason, "Junk clean up not started"),
                    }
                    let taken = started.is_ok();
                    let (ready, written) = executor
                        .spawn(async move {
                            let written = super::state::path()
                                .and_then(|path| started_at(&path, &ready, started));
                            (ready, written)
                        })
                        .await;
                    if let Err(error) = written {
                        tracing::warn!(%error, "Junk clean up start not recorded");
                    }
                    if taken {
                        running = Some(ready);
                    }
                }
                Ok(Polled {
                    ready: Some(ready), ..
                }) => {
                    let started = cx.update(crate::window::start_scheduled_cleanup);
                    match &started {
                        Ok(_) => tracing::info!(at = %ready.at, "Scheduled clean up started"),
                        Err(reason) => tracing::info!(?reason, "Scheduled clean up not started"),
                    }
                    let local = started.as_ref().ok().copied();
                    let started = started.map(drop);
                    let taken = started.is_ok();
                    let (ready, written) = executor
                        .spawn(async move {
                            let written = super::state::path()
                                .and_then(|path| started_at(&path, &ready, started));
                            (ready, written)
                        })
                        .await;
                    if let Err(error) = written {
                        tracing::warn!(%error, "Scheduled clean up start not recorded");
                    }
                    if taken {
                        devices = local.filter(|_| ready.devices).map(Round::after);
                        running = Some(ready);
                    }
                }
                Ok(polled) => {
                    tracing::debug!(
                        checked = ?polled.checked,
                        junk = ?polled.junk,
                        "Scheduled clean up checked"
                    )
                }
                Err(error) => tracing::warn!(%error, "Scheduled clean up check failed"),
            }
        }
    })
    .detach();
}

/// Writes the records waiting in memory to the state file at `path`, which
/// is resolved and read only when there are some. Blocking.
pub(crate) fn drain_with(path: impl FnOnce() -> crate::Result<PathBuf>) -> crate::Result<()> {
    if !run::has_pending() {
        return Ok(());
    }
    let path = path()?;
    drain_at(&path, run::take_pending())
}

/// The loop's check of the user's state file and config. Blocking.
fn check_now(facts: Option<Facts>, since_launch: Duration) -> crate::Result<Polled> {
    check_with(
        super::state::path,
        || crate::config::Config::load().map(|config| config.cleanup),
        facts,
        since_launch,
        Utc::now(),
        crate::power::battery::on_battery,
    )
}

/// The loop's check, run off the UI thread: the state file at `path`, the
/// `[cleanup]` table `config` reads now, so a confirm saved since the
/// windows last reloaded is never undone, and the windows' `facts` (None
/// with no window, which writes the waiting records and nothing more).
/// The path is known before records leave the queue, so a missing one
/// keeps them. A config that cannot be read disarms and runs nothing. A
/// due job is begun ([`begin_at`]), which the caller then starts. Blocking.
pub(crate) fn check_with(
    path: impl FnOnce() -> crate::Result<PathBuf>,
    config: impl FnOnce() -> crate::Result<Cleanup>,
    facts: Option<Facts>,
    since_launch: Duration,
    now: DateTime<Utc>,
    battery: impl FnOnce() -> Option<bool>,
) -> crate::Result<Polled> {
    let path = path()?;
    let pending = run::take_pending();
    let Some(facts) = facts else {
        return drain_at(&path, pending).map(|()| Polled::default());
    };
    let cleanup = match config() {
        Ok(cleanup) => cleanup,
        Err(error) => {
            drain_at(&path, pending)?;
            return Err(error);
        }
    };
    let check = Check {
        every_hours: cleanup.auto_every_hours,
        facts,
        junk: JunkCheck::of(&cleanup),
        now,
        scopes: cleanup.auto_scopes(),
        since_launch,
    };
    poll_at(&path, &check, pending, battery)
}

/// The check of both jobs of the state file at `path`: the files job, then
/// the junk job, beginning at most one. Blocking.
pub(crate) fn poll_at(
    path: &Path,
    check: &Check,
    pending: Vec<Record>,
    battery: impl FnOnce() -> Option<bool>,
) -> crate::Result<Polled> {
    let (checked, ready) = match check_at(path, check, pending, battery)? {
        Checked::Due => begun(begin_at(path, check)?),
        checked => (checked, None),
    };
    let junk = match check_junk_at(path, check, ready.is_some()) {
        Ok(junk) => junk,
        // The files job begun holds the run lock: a junk skip that could
        // not be written must not drop it. Junk would have skipped busy.
        Err(error) if ready.is_some() => {
            tracing::warn!(%error, "Junk process clean up skip not recorded");
            Checked::Skipped(SkipReason::Busy)
        }
        Err(error) => return Err(error),
    };
    let (junk, ready) = match junk {
        Checked::Due => begun(begin_kind_at(path, check, JobKind::Processes)?),
        junk => (junk, ready),
    };
    Ok(Polled {
        checked: Some(checked),
        junk: Some(junk),
        ready,
    })
}

/// What one of the loop's checks found, and the job it began when one was
/// due; None with no window to read the config from.
#[derive(Debug, Default)]
pub(crate) struct Polled {
    /// The files job's.
    pub(crate) checked: Option<Checked>,
    /// The junk process job's.
    pub(crate) junk: Option<Checked>,
    /// The due job, begun: start it, and hold this until it settles. At
    /// most one begins per check, the files job first.
    pub(crate) ready: Option<Ready>,
}

/// What the windows show that may keep a due job from running; None with
/// no window, so nothing is disarmed or run.
fn gather(cx: &mut gpui::App) -> Option<Facts> {
    let mut facts = Facts {
        busy: run::active().is_some() || crate::window::cleanup_scan_running(),
        ..Facts::default()
    };
    let mut any = false;
    for handle in crate::autopilot::windows(cx) {
        let Ok(view) = handle.read(cx) else {
            continue;
        };
        any = true;
        facts = facts.and(view.housekeeping_facts());
    }
    any.then_some(facts)
}

/// A window's config was read again: disarms what the config turns off,
/// off the UI thread, reading the config there and writing only on a
/// change.
pub(crate) fn follow_config(cx: &gpui::App) {
    // Under test a window's config is a fixture's, never the user's: it
    // must not disarm the user's real state.
    #[cfg(not(test))]
    cx.background_executor()
        .spawn(async move {
            let followed = follow_with(super::state::path, || {
                crate::config::Config::load()
                    .map(|config| (config.cleanup.auto_scopes(), config.cleanup.junk_scopes()))
            });
            match followed {
                Ok(true) => tracing::info!("Automatic clean up disarmed: turned off in the config"),
                Ok(false) => {}
                Err(error) => tracing::warn!(%error, "Automatic clean up state not followed"),
            }
        })
        .detach();
    #[cfg(test)]
    let _ = cx;
}
