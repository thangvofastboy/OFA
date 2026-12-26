//! Scheduled clean ups: when one is due, and the check the app's loop runs.
//!
//! The loop ([`install`], normal launches only) wakes every [`TICK`]. Every
//! [`CHECK_EVERY`], and sooner when a run's record waits to be written, it
//! gathers what the windows show on the UI thread and runs [`check_at`] on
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
use super::{
    Record,
    lock::{RunLock, try_run_lock},
    run,
    state::{Read, Skip, SkipReason, read_at, update_at, update_if_at},
};
use crate::config::{AutoScopes, Cleanup};
use chrono::{DateTime, Utc};
use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

/// How long after launch the first scheduled run may start.
pub(crate) const STARTUP_GRACE: Duration = Duration::from_secs(10 * 60);
/// How often the loop checks whether a job is due.
pub(crate) const CHECK_EVERY: Duration = Duration::from_secs(5 * 60);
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
    pub(crate) now: DateTime<Utc>,
    /// The effective config's automatic scopes.
    pub(crate) scopes: AutoScopes,
    /// How long the app has run, on the monotonic clock.
    pub(crate) since_launch: Duration,
}

impl Check {
    /// When the files job of `read` runs next.
    fn due(&self, read: &Read) -> Due {
        let active = read.state.active(self.scopes).schedule;
        let every = i64::try_from(self.every_hours)
            .ok()
            .filter(|hours| *hours > 0)
            .and_then(chrono::Duration::try_hours)
            .filter(|_| active);
        due(
            self.now,
            read.state.jobs.files.last_attempt,
            every,
            self.since_launch,
        )
    }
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
    let read = write_changes(path, Some(check.scopes), pending)?;
    match check.due(&read) {
        Due::Off => return Ok(Checked::Off),
        Due::Grace(at) | Due::NotYet(at) => return Ok(Checked::Waiting(at)),
        Due::Now => {}
    }
    let Some(reason) = check.facts.guard(battery()) else {
        return Ok(Checked::Due);
    };
    record_skip(path, &read, reason, check.now)?;
    Ok(Checked::Skipped(reason))
}

/// Writes `pending` records without looking at the config, for a check
/// with no window to read it from. Blocking.
pub(crate) fn drain_at(path: &Path, pending: Vec<Record>) -> crate::Result<()> {
    write_changes(path, None, pending).map(drop)
}

/// Disarms every scope `scopes` turns off, writing only when that changes
/// anything, checked again under the lock. Returns whether it did.
/// Blocking.
pub(crate) fn follow_at(path: &Path, scopes: AutoScopes) -> crate::Result<bool> {
    let read = read_at(path);
    if !read.state.clone().follow_config(scopes) {
        return Ok(false);
    }
    update_if_at(path, |state| {
        let changed = state.follow_config(scopes);
        (changed, changed)
    })
}

/// [`follow_at`] with the state file at `path` and the scopes `config`
/// reads now, when the work runs: a hook queued before a confirm must not
/// disarm it with the scopes of the config before. A config that cannot
/// be read disarms nothing. Blocking.
pub(crate) fn follow_with(
    path: impl FnOnce() -> crate::Result<PathBuf>,
    config: impl FnOnce() -> crate::Result<AutoScopes>,
) -> crate::Result<bool> {
    let path = path()?;
    follow_at(&path, config()?)
}

/// The state at `path` after disarming what `scopes` turns off and adding
/// `pending`, written only when either changes it.
fn write_changes(
    path: &Path,
    scopes: Option<AutoScopes>,
    pending: Vec<Record>,
) -> crate::Result<Read> {
    let read = read_at(path);
    let disarms = scopes.is_some_and(|scopes| read.state.clone().follow_config(scopes));
    if !disarms && pending.is_empty() {
        return Ok(read);
    }
    let written = update_if_at(path, |state| {
        // Under the lock the disarm may have been written already.
        let disarmed = scopes.is_some_and(|scopes| state.follow_config(scopes));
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

/// Records `reason` as the files job's last skip, unless `read` already
/// says so.
fn record_skip(
    path: &Path,
    read: &Read,
    reason: SkipReason,
    now: DateTime<Utc>,
) -> crate::Result<()> {
    let files = &read.state.jobs.files;
    // A streak of the same reason keeps the time it began, until an attempt
    // after it ends the streak.
    let same_streak = files.last_skip.is_some_and(|skip| {
        skip.reason == reason && files.last_attempt.is_none_or(|attempt| attempt <= skip.at)
    });
    if same_streak {
        return Ok(());
    }
    tracing::info!(?reason, "Scheduled clean up skipped");
    update_at(path, |state| {
        state.jobs.files.last_skip = Some(Skip { at: now, reason });
    })
}

/// A due job begun: its attempt is stamped and the run lock held, until
/// this drops after its record is written.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the scheduled run begins in P5.T11")
)]
#[derive(Debug)]
pub(crate) struct Ready {
    pub(crate) at: DateTime<Utc>,
    _lock: RunLock,
}

/// What starting a due job found.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the scheduled run begins in P5.T11")
)]
#[derive(Debug)]
pub(crate) enum Begun {
    // keep-sorted start
    /// No longer due: another process ran it, or it was turned off.
    NotDue,
    Ready(Ready),
    Skipped(SkipReason),
    // keep-sorted end
}

/// Starts the files job [`check_at`] found due: takes the run lock, checks
/// due again under it and stamps `last_attempt`. Another process holding
/// the lock is a skip. Blocking.
#[cfg_attr(
    not(test),
    expect(dead_code, reason = "the scheduled run begins in P5.T11")
)]
pub(crate) fn begin_at(path: &Path, check: &Check) -> crate::Result<Begun> {
    let Some(lock) = try_run_lock(path)? else {
        record_skip(path, &read_at(path), SkipReason::OtherProcess, check.now)?;
        return Ok(Begun::Skipped(SkipReason::OtherProcess));
    };
    let stamped = update_if_at(path, |state| {
        let read = Read {
            found: super::state::Found::Ok,
            state: state.clone(),
        };
        let now = check.due(&read) == Due::Now;
        if now {
            state.jobs.files.last_attempt = Some(check.now);
        }
        (now, now)
    })?;
    if !stamped {
        return Ok(Begun::NotDue);
    }
    tracing::info!(at = %check.now, "Scheduled clean up begins");
    Ok(Begun::Ready(Ready {
        at: check.now,
        _lock: lock,
    }))
}

/// Starts the loop; normal launches only. Each check reads the state file,
/// the lock and the battery on the background executor.
pub(crate) fn install(cx: &mut gpui::App) {
    let launched = Instant::now();
    cx.spawn(async move |cx: &mut gpui::AsyncApp| {
        let executor = cx.background_executor().clone();
        let mut last_check: Option<Instant> = None;
        loop {
            executor.timer(TICK).await;
            let full = last_check.is_none_or(|at| at.elapsed() >= CHECK_EVERY);
            if !full && !run::has_pending() {
                continue;
            }
            let facts = cx.update(gather);
            let since_launch = launched.elapsed();
            let checked = executor
                .spawn(async move { check_now(facts, since_launch) })
                .await;
            if full {
                last_check = Some(Instant::now());
            }
            match checked {
                // The run itself starts from P5.T11 on.
                Ok(Some(Checked::Due)) => {
                    tracing::debug!("Scheduled clean up due; nothing runs it yet");
                }
                Ok(checked) => tracing::debug!(?checked, "Scheduled clean up checked"),
                Err(error) => tracing::warn!(%error, "Scheduled clean up check failed"),
            }
        }
    })
    .detach();
}

/// The loop's check of the user's state file and config. Blocking.
fn check_now(facts: Option<Facts>, since_launch: Duration) -> crate::Result<Option<Checked>> {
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
/// keeps them. A config that cannot be read disarms and runs nothing.
/// Blocking.
pub(crate) fn check_with(
    path: impl FnOnce() -> crate::Result<PathBuf>,
    config: impl FnOnce() -> crate::Result<Cleanup>,
    facts: Option<Facts>,
    since_launch: Duration,
    now: DateTime<Utc>,
    battery: impl FnOnce() -> Option<bool>,
) -> crate::Result<Option<Checked>> {
    let path = path()?;
    let pending = run::take_pending();
    let Some(facts) = facts else {
        return drain_at(&path, pending).map(|()| None);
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
        now,
        scopes: cleanup.auto_scopes(),
        since_launch,
    };
    check_at(&path, &check, pending, battery).map(Some)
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
                crate::config::Config::load().map(|config| config.cleanup.auto_scopes())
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
