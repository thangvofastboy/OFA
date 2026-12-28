//! A scheduled job goes on to the SSH devices once its run on this machine
//! ended: each device once by its SSH target, a device no window reaches,
//! or whose window refuses, recorded skipped with why, and the job holds
//! the run lock while a device's run goes on.
use super::*;
use crate::housekeeping::{
    devices::{Device, Round},
    run::{record_skip, take_pending},
};

fn device(target: &str, connected: bool) -> Device {
    Device {
        connected,
        target: target.into(),
    }
}

#[test]
fn each_device_runs_once_in_turn_and_the_job_holds_while_one_runs() {
    let devices = [device("user@b", true), device("user@c", true)];
    let mut round = Round::default();
    let mut started = Vec::new();
    let mut skipped = Vec::new();
    let mut went = Vec::new();
    for _ in 0..4 {
        went.push(round.advance(
            &devices,
            |target| {
                started.push(target.to_owned());
                Ok(())
            },
            |target, why| skipped.push((target.to_owned(), why)),
        ));
    }
    // A run started holds the lock; once every device had its turn the
    // job lets it go.
    assert_eq!(went, [true, true, false, false]);
    assert_eq!(started, ["user@b", "user@c"]);
    assert!(skipped.is_empty());
    assert!(!round.advance(&devices, |_| Ok(()), |_, _| {}));
}

#[test]
fn one_target_shown_twice_runs_once() {
    // Two windows, or two sessions, on the same device.
    let devices = [device("user@b", true), device("user@b", true)];
    let mut round = Round::default();
    let mut started = 0;
    while round.advance(
        &devices,
        |_| {
            started += 1;
            Ok(())
        },
        |_, _| {},
    ) {}
    assert_eq!(started, 1);
}

#[test]
fn an_unreached_or_refusing_device_is_skipped_with_why_and_the_next_goes_on() {
    let devices = [
        device("user@a", false),
        device("user@b", true),
        device("user@c", true),
    ];
    let mut round = Round::default();
    let mut skipped = Vec::new();
    let mut started = Vec::new();
    let went = round.advance(
        &devices,
        |target| {
            if target == "user@b" {
                return Err(HostSkip::Busy);
            }
            started.push(target.to_owned());
            Ok(())
        },
        |target, why| skipped.push((target.to_owned(), why)),
    );
    assert!(went);
    assert_eq!(started, ["user@c"]);
    assert_eq!(
        skipped,
        [
            ("user@a".to_owned(), HostSkip::Disconnected),
            ("user@b".to_owned(), HostSkip::Busy)
        ]
    );
}

#[test]
fn a_skipped_device_is_recorded_on_its_host_with_why_and_nothing_removed() {
    record_skip("user@b", Trigger::Schedule, HostSkip::Unidentified);
    let pending = take_pending();
    assert_eq!(pending.len(), 1);
    let record = &pending[0];
    assert_eq!(record.host.as_deref(), Some("user@b"));
    assert_eq!(record.skipped, Some(HostSkip::Unidentified));
    assert_eq!(record.outcome, Outcome::Done);
    assert_eq!(record.result, JobResult::nothing(JobKind::Files));
    assert_eq!(record.trigger, Trigger::Schedule);
    assert!(record.items.is_empty());
    // Each skip is its own run.
    record_skip("user@c", Trigger::Schedule, HostSkip::Disconnected);
    record_skip("user@d", Trigger::Schedule, HostSkip::Disconnected);
    let pending = take_pending();
    assert_ne!(pending[0].id, pending[1].id);
}

#[test]
fn a_skip_is_written_beside_the_record_and_an_older_record_has_none() {
    let mut skipped = record(JobKind::Files, 1, Vec::new());
    skipped.skipped = Some(HostSkip::InUse);
    let json = serde_json::to_value(&skipped).unwrap();
    assert_eq!(json["skipped"], "in_use");
    assert_eq!(serde_json::from_value::<Record>(json).unwrap(), skipped);
    let older = record(JobKind::Files, 2, Vec::new());
    assert_eq!(older.skipped, None);
    assert!(
        serde_json::to_value(&older)
            .unwrap()
            .get("skipped")
            .is_none()
    );
}

#[test]
fn a_skipped_device_is_claimed_by_nothing_and_queued_at_once() {
    // A skip holds no claim: another run may claim at once.
    record_skip("user@b", Trigger::Schedule, HostSkip::Disconnected);
    assert!(crate::housekeeping::run::active().is_none());
    assert!(crate::housekeeping::run::claim(start(Some(Trigger::Schedule))).is_some());
}

#[test]
fn a_job_goes_on_to_the_devices_only_with_ssh_on_and_confirmed() {
    use crate::config::AutoScopes;
    use crate::housekeeping::schedule::{Begun, begin_at};
    let with_ssh = AutoScopes {
        schedule: true,
        ssh: true,
        ..AutoScopes::default()
    };
    let devices = |grant: AutoScopes, scopes: AutoScopes| {
        let (_dir, path) = state_file();
        crate::housekeeping::state::update_at(&path, |state| {
            state.grant_settings(grant, at(-24 * 60))
        })
        .unwrap();
        let check = schedule::Check {
            scopes,
            ..check(at(0))
        };
        let Begun::Ready(ready) = begin_at(&path, &check).unwrap() else {
            panic!("a due run begins");
        };
        ready.devices
    };
    assert!(devices(with_ssh, with_ssh));
    // On in the config but never confirmed: this machine only.
    let schedule = AutoScopes {
        ssh: false,
        ..with_ssh
    };
    assert!(!devices(schedule, with_ssh));
    // Confirmed once, turned off since.
    assert!(!devices(with_ssh, schedule));
}

#[test]
fn a_cancelled_run_ends_the_job_and_every_device_left_is_recorded_cancelled() {
    use crate::housekeeping::run::{claim, ended_as};
    let devices = [
        device("user@b", true),
        device("user@c", true),
        device("user@d", false),
    ];
    let held = claim(start(Some(Trigger::Schedule))).unwrap();
    let id = held.id();
    let mut round = Round::after(id);
    assert!(!round.cancelled(ended_as), "not ended yet");
    // The person cancels the run on this machine.
    drop(held);
    assert_eq!(ended_as(id), Some(Outcome::Cancelled));
    assert!(round.cancelled(ended_as));
    let mut skipped = Vec::new();
    round.end(&devices, HostSkip::Cancelled, |target, why| {
        skipped.push((target.to_owned(), why))
    });
    assert_eq!(
        skipped,
        ["user@b", "user@c", "user@d"].map(|target| (target.to_owned(), HostSkip::Cancelled))
    );
    // Nothing is left to start.
    assert!(!round.advance(&devices, |_| panic!("nothing is contacted"), |_, _| {}));
}

#[test]
fn a_run_that_finished_goes_on_to_the_devices() {
    use crate::housekeeping::run::{claim, ended_as};
    let mut held = claim(start(Some(Trigger::Schedule))).unwrap();
    let id = held.id();
    held.settle(
        Outcome::Done,
        JobResult::nothing(JobKind::Files),
        Vec::new(),
    );
    drop(held);
    assert!(!Round::after(id).cancelled(ended_as));
    // A device's run cancelled ends the job as well.
    let device_run = claim(start(Some(Trigger::Schedule))).unwrap();
    let mut round = Round::after(id);
    round.ran(Some(device_run.id()));
    drop(device_run);
    assert!(round.cancelled(ended_as));
}

#[test]
fn a_cancel_is_still_read_after_later_runs_are_recorded() {
    use crate::housekeeping::run::{claim, ended_as, record_skip};
    let cancelled = claim(start(Some(Trigger::Schedule))).unwrap();
    let id = cancelled.id();
    drop(cancelled);
    // Another claimant's run and device skips are recorded before the loop
    // looks: the cancel is not erased.
    let mut later = claim(start(Some(Trigger::Schedule))).unwrap();
    let later_id = later.id();
    later.settle(
        Outcome::Done,
        JobResult::nothing(JobKind::Files),
        Vec::new(),
    );
    drop(later);
    record_skip("user@b", Trigger::Schedule, HostSkip::Disconnected);
    assert_eq!(ended_as(id), Some(Outcome::Cancelled));
    assert_eq!(ended_as(later_id), Some(Outcome::Done));
    assert!(Round::after(id).cancelled(ended_as));
}
