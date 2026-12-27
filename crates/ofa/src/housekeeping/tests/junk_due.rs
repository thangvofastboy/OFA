//! The junk process clean up's schedule: minutes with the check's slack,
//! off unless armed, its own guards and stamps, and one job begun per check
//! with the files job first.
use super::*;
use crate::{
    config::{AutoScopes, Cleanup, JunkScopes},
    housekeeping::{
        lock::try_run_lock,
        schedule::{
            Check, Checked, Due, Facts, JunkCheck, attempted_at, check_with, follow_with,
            junk::{check_junk_at, holding, junk_due, junk_guard},
            poll_at, started_at,
        },
        state::{Found, Granter, Read, SkipReason, State, junk::JunkScope, read_at, update_at},
    },
};
use std::time::Duration;

const SCHEDULE: JunkScopes = JunkScopes {
    docker: false,
    schedule: true,
};

fn hour() -> Duration {
    Duration::from_secs(60 * 60)
}

fn seconds(seconds: i64) -> chrono::Duration {
    chrono::Duration::seconds(seconds)
}

/// A state whose junk schedule is armed when `armed`, last attempted at
/// `last`.
fn read(armed: bool, last: Option<chrono::DateTime<chrono::Utc>>) -> Read {
    let mut state = State::default();
    if armed {
        state
            .grant_junk(JunkScope::Schedule, &Granter::Settings, at(-24 * 60))
            .unwrap();
    }
    state.jobs.processes.last_attempt = last;
    Read {
        found: Found::Ok,
        state,
    }
}

/// The junk schedule turned on and confirmed in Settings a day ago.
fn junk_armed(path: &std::path::Path) {
    update_at(path, |state| {
        state
            .grant_junk(JunkScope::Schedule, &Granter::Settings, at(-24 * 60))
            .unwrap();
    })
    .unwrap();
}

fn every_15() -> Cleanup {
    Cleanup {
        junk_every_minutes: 15,
        ..Cleanup::default()
    }
}

/// What a supported machine not running as root knows, with the junk
/// schedule on.
fn junk_check() -> JunkCheck {
    JunkCheck {
        every_minutes: 15,
        runs_as_root: false,
        scopes: SCHEDULE,
        supported: true,
    }
}

fn facts() -> Facts {
    check(at(0)).facts
}

/// The loop's check of `path` at `now` with `cleanup`, an hour after
/// launch, on a supported machine not running as root whatever the host.
/// With no window it goes through the loop's own entry, which reads nothing
/// of the machine then.
fn loop_check(
    path: &std::path::Path,
    cleanup: Cleanup,
    facts: Option<Facts>,
    now: chrono::DateTime<chrono::Utc>,
    battery: Option<bool>,
) -> schedule::Polled {
    let Some(facts) = facts else {
        return check_with(
            || Ok(path.to_path_buf()),
            || Ok(cleanup),
            None,
            hour(),
            now,
            move || battery,
        )
        .unwrap();
    };
    let check = Check {
        every_hours: cleanup.auto_every_hours,
        facts,
        junk: JunkCheck {
            every_minutes: cleanup.junk_every_minutes,
            scopes: cleanup.junk_scopes(),
            ..junk_check()
        },
        now,
        scopes: cleanup.auto_scopes(),
        since_launch: hour(),
    };
    poll_at(path, &check, Vec::new(), move || battery).unwrap()
}

#[test]
fn junk_runs_every_so_many_minutes() {
    let last = Some(at(0));
    assert_eq!(
        junk_due(&read(true, last), SCHEDULE, 15, at(15), hour()),
        Due::Now
    );
    assert_eq!(
        junk_due(&read(true, last), SCHEDULE, 15, at(14), hour()),
        Due::NotYet(at(15))
    );
    assert_eq!(
        junk_due(&read(true, last), SCHEDULE, 60, at(59), hour()),
        Due::NotYet(at(60))
    );
    assert_eq!(
        junk_due(&read(true, last), SCHEDULE, 60, at(60), hour()),
        Due::Now
    );
    assert_eq!(
        junk_due(&read(true, None), SCHEDULE, 1440, at(0), hour()),
        Due::Now
    );
}

#[test]
fn a_check_a_little_early_by_the_wall_clock_is_still_due() {
    let last = Some(at(0));
    let due = |now| junk_due(&read(true, last), SCHEDULE, 15, now, hour());
    assert_eq!(due(at(15) - seconds(1)), Due::Now);
    // The slack is one loop tick, 30 s, and no more.
    assert_eq!(due(at(15) - seconds(30)), Due::Now);
    assert_eq!(due(at(15) - seconds(31)), Due::NotYet(at(15)));
    assert_eq!(due(at(1)), Due::NotYet(at(15)));
}

#[test]
fn the_startup_grace_holds_junk_runs_too() {
    let due = junk_due(
        &read(true, None),
        SCHEDULE,
        15,
        at(0),
        Duration::from_secs(4 * 60),
    );
    assert_eq!(due, Due::Grace(at(6)));
}

#[test]
fn junk_runs_never_unless_on_and_armed() {
    assert_eq!(
        junk_due(&read(false, None), SCHEDULE, 15, at(0), hour()),
        Due::Off
    );
    assert_eq!(
        junk_due(&read(true, None), JunkScopes::default(), 15, at(0), hour()),
        Due::Off
    );
    assert_eq!(
        junk_due(&read(true, None), SCHEDULE, 0, at(0), hour()),
        Due::Off
    );
    // The file clean up's schedule armed does not count.
    let mut files = read(false, None);
    files.state.grant_settings(
        AutoScopes {
            schedule: true,
            ..AutoScopes::default()
        },
        at(0),
    );
    assert_eq!(junk_due(&files, SCHEDULE, 15, at(0), hour()), Due::Off);
}

#[test]
fn the_junk_guards_come_in_order() {
    let clear = facts();
    let busy = Facts {
        busy: true,
        local_peer: false,
        ..clear
    };
    let worst = JunkCheck {
        runs_as_root: true,
        supported: false,
        ..junk_check()
    };
    assert_eq!(junk_guard(busy, &worst, false), Some(SkipReason::Busy));
    let alone = Facts {
        local_peer: false,
        ..clear
    };
    assert_eq!(
        junk_guard(alone, &worst, false),
        Some(SkipReason::NoLocalPeer)
    );
    assert_eq!(
        junk_guard(clear, &worst, false),
        Some(SkipReason::RunsAsRoot)
    );
    let foreign = JunkCheck {
        supported: false,
        ..junk_check()
    };
    assert_eq!(
        junk_guard(clear, &foreign, false),
        Some(SkipReason::Unsupported)
    );
    assert_eq!(
        junk_guard(clear, &junk_check(), false),
        Some(SkipReason::NotConfirmed)
    );
    assert_eq!(junk_guard(clear, &junk_check(), true), None);
}

#[test]
fn a_drawer_or_a_countdown_does_not_keep_junk_from_running() {
    let drawer = Facts {
        countdown: true,
        drawer_open: true,
        ..facts()
    };
    assert_eq!(junk_guard(drawer, &junk_check(), true), None);
}

#[test]
fn battery_does_not_keep_junk_from_running() {
    let (_dir, path) = state_file();
    junk_armed(&path);
    let polled = loop_check(&path, every_15(), Some(facts()), at(0), Some(true));
    assert_eq!(polled.checked, Some(Checked::Off));
    assert_eq!(polled.junk, Some(Checked::Due));
    assert_eq!(
        polled.ready.as_ref().map(|ready| ready.kind),
        Some(JobKind::Processes)
    );
}

#[test]
fn one_job_begins_per_check_and_the_files_job_goes_first() {
    let (_dir, path) = state_file();
    armed(&path);
    junk_armed(&path);
    let both = Cleanup {
        auto_every_hours: 24,
        ..every_15()
    };
    let polled = loop_check(&path, both.clone(), Some(facts()), at(0), None);
    assert_eq!(polled.checked, Some(Checked::Due));
    assert_eq!(polled.junk, Some(Checked::Skipped(SkipReason::Busy)));
    let ready = polled.ready.unwrap();
    assert_eq!(ready.kind, JobKind::Files);
    started_at(&path, &ready, Ok(())).unwrap();
    drop(ready);
    let jobs = read_at(&path).state.jobs;
    assert_eq!(jobs.processes.last_skip.unwrap().reason, SkipReason::Busy);
    assert_eq!(jobs.processes.last_attempt, None);
    assert_eq!(jobs.files.last_skip, None);
    // The next check: the files job is not due again yet, so junk begins.
    let polled = loop_check(&path, both, Some(facts()), at(15), None);
    assert!(matches!(polled.checked, Some(Checked::Waiting(_))));
    assert_eq!(polled.junk, Some(Checked::Due));
    let ready = polled.ready.unwrap();
    assert_eq!(ready.kind, JobKind::Processes);
    started_at(&path, &ready, Ok(())).unwrap();
    let jobs = read_at(&path).state.jobs;
    assert_eq!(jobs.processes.last_attempt, Some(at(15)));
    assert_eq!(jobs.files.last_attempt, Some(at(0)));
}

#[test]
fn a_junk_skip_never_touches_the_files_stamps() {
    let (_dir, path) = state_file();
    junk_armed(&path);
    let alone = Facts {
        local_peer: false,
        ..facts()
    };
    let polled = loop_check(&path, every_15(), Some(alone), at(0), None);
    assert_eq!(polled.junk, Some(Checked::Skipped(SkipReason::NoLocalPeer)));
    assert!(polled.ready.is_none());
    let jobs = read_at(&path).state.jobs;
    assert_eq!(
        jobs.processes.last_skip.unwrap().reason,
        SkipReason::NoLocalPeer
    );
    assert_eq!(jobs.files, Default::default());
}

#[test]
fn a_files_skip_never_touches_the_junk_stamps() {
    let (_dir, path) = state_file();
    armed(&path);
    let drawer = Facts {
        drawer_open: true,
        ..facts()
    };
    let daily = Cleanup {
        auto_every_hours: 24,
        ..Cleanup::default()
    };
    let polled = loop_check(&path, daily, Some(drawer), at(0), None);
    assert_eq!(
        polled.checked,
        Some(Checked::Skipped(SkipReason::DrawerOpen))
    );
    assert_eq!(polled.junk, Some(Checked::Off));
    assert_eq!(read_at(&path).state.jobs.processes, Default::default());
}

#[test]
fn an_attempt_is_stamped_on_its_own_kind() {
    let (_dir, path) = state_file();
    attempted_at(&path, JobKind::Processes, at(3)).unwrap();
    let jobs = read_at(&path).state.jobs;
    assert_eq!(jobs.processes.last_attempt, Some(at(3)));
    assert_eq!(jobs.files.last_attempt, None);
    attempted_at(&path, JobKind::Files, at(4)).unwrap();
    let jobs = read_at(&path).state.jobs;
    assert_eq!(jobs.files.last_attempt, Some(at(4)));
    assert_eq!(jobs.processes.last_attempt, Some(at(3)));
}

#[test]
fn a_junk_run_no_window_took_keeps_its_interval() {
    let (_dir, path) = state_file();
    junk_armed(&path);
    let polled = loop_check(&path, every_15(), Some(facts()), at(0), None);
    let ready = polled.ready.unwrap();
    started_at(&path, &ready, Err(SkipReason::NoLocalPeer)).unwrap();
    let jobs = read_at(&path).state.jobs;
    assert_eq!(jobs.processes.last_attempt, None);
    assert_eq!(
        jobs.processes.last_skip.unwrap().reason,
        SkipReason::NoLocalPeer
    );
    assert_eq!(jobs.files, Default::default());
}

#[test]
fn junk_with_the_run_lock_held_elsewhere_is_skipped_as_another_process() {
    let (_dir, path) = state_file();
    junk_armed(&path);
    let _other = try_run_lock(&path).unwrap().unwrap();
    let polled = loop_check(&path, every_15(), Some(facts()), at(0), None);
    assert_eq!(
        polled.junk,
        Some(Checked::Skipped(SkipReason::OtherProcess))
    );
    assert!(polled.ready.is_none());
    let jobs = read_at(&path).state.jobs;
    assert_eq!(
        jobs.processes.last_skip.unwrap().reason,
        SkipReason::OtherProcess
    );
    assert_eq!(jobs.files, Default::default());
}

#[test]
fn junk_refuses_as_root_or_off_linux_on_the_check() {
    for (junk, reason) in [
        (
            JunkCheck {
                runs_as_root: true,
                ..junk_check()
            },
            SkipReason::RunsAsRoot,
        ),
        (
            JunkCheck {
                supported: false,
                ..junk_check()
            },
            SkipReason::Unsupported,
        ),
    ] {
        let (_dir, path) = state_file();
        junk_armed(&path);
        let checked = check_junk_at(
            &path,
            &Check {
                junk,
                ..check(at(0))
            },
            false,
        )
        .unwrap();
        assert_eq!(checked, Checked::Skipped(reason));
        let jobs = read_at(&path).state.jobs;
        assert_eq!(jobs.processes.last_skip.unwrap().reason, reason);
        assert_eq!(jobs.files, Default::default());
    }
}

#[test]
fn with_no_window_the_check_never_begins_junk() {
    let (_dir, path) = state_file();
    junk_armed(&path);
    let polled = loop_check(&path, every_15(), None, at(0), None);
    assert_eq!(polled.junk, None);
    assert!(polled.ready.is_none());
}

#[test]
fn the_check_disarms_junk_turned_off_in_the_config() {
    let (_dir, path) = state_file();
    junk_armed(&path);
    // Nothing of the file clean up changes, and still the disarm is written.
    let polled = loop_check(&path, Cleanup::default(), Some(facts()), at(0), None);
    assert_eq!(polled.junk, Some(Checked::Off));
    let state = read_at(&path).state;
    assert!(!state.consent.processes.schedule.armed);
    assert_eq!(
        state.consent.processes.schedule.settings,
        Some(at(-24 * 60))
    );
}

#[test]
fn the_config_hook_disarms_junk_turned_off() {
    let (_dir, path) = state_file();
    junk_armed(&path);
    let on = (AutoScopes::default(), SCHEDULE);
    assert!(!follow_with(|| Ok(path.clone()), || Ok(on)).unwrap());
    assert!(read_at(&path).state.consent.processes.schedule.armed);
    let off = (AutoScopes::default(), JunkScopes::default());
    assert!(follow_with(|| Ok(path.clone()), || Ok(off)).unwrap());
    assert!(!read_at(&path).state.consent.processes.schedule.armed);
}

#[cfg(unix)]
#[test]
fn a_junk_skip_that_cannot_be_written_keeps_the_begun_files_job() {
    use std::os::unix::fs::PermissionsExt;
    // Root writes into a read-only directory, so it cannot stand in here.
    if rustix::process::geteuid().is_root() {
        return;
    }
    let (dir, path) = state_file();
    armed(&path);
    junk_armed(&path);
    // Both locks exist already, so only writing the state needs the
    // directory, which is then made read-only.
    drop(try_run_lock(&path).unwrap());
    update_at(&path, |_| ()).unwrap();
    let both = Cleanup {
        auto_every_hours: 24,
        ..every_15()
    };
    let read_only = std::fs::Permissions::from_mode(0o500);
    std::fs::set_permissions(dir.path(), read_only).unwrap();
    let polled = std::panic::catch_unwind(|| loop_check(&path, both, Some(facts()), at(0), None));
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
    let polled = polled.unwrap();
    assert_eq!(polled.checked, Some(Checked::Due));
    assert_eq!(polled.junk, Some(Checked::Skipped(SkipReason::Busy)));
    assert_eq!(polled.ready.map(|ready| ready.kind), Some(JobKind::Files));
    // The skip was not written.
    assert_eq!(read_at(&path).state.jobs.processes.last_skip, None);
}

#[test]
fn junk_due_while_the_loop_holds_a_finished_run_s_lock_skips_busy() {
    let (_dir, path) = state_file();
    junk_armed(&path);
    // The loop keeps the files run's lock until its record is written.
    let _held = try_run_lock(&path).unwrap().unwrap();
    let held = holding(Some(facts()), true);
    let polled = loop_check(&path, every_15(), held, at(0), None);
    assert_eq!(polled.junk, Some(Checked::Skipped(SkipReason::Busy)));
    assert_eq!(
        read_at(&path)
            .state
            .jobs
            .processes
            .last_skip
            .unwrap()
            .reason,
        SkipReason::Busy
    );
    assert_eq!(holding(Some(facts()), false), Some(facts()));
    assert_eq!(holding(None, true), None);
}
