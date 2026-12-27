use super::*;
use crate::housekeeping::{
    run::{MAX_PENDING, RunId, active, cancel, claim, take_pending},
    schedule::{Checked, Facts, check_at, follow_at},
    state::{SkipReason, read_at, update_at},
};

#[test]
fn one_run_at_a_time_and_the_claim_names_its_window() {
    let held = claim(start(None)).unwrap();
    assert!(claim(start(None)).is_none());
    let running = active().unwrap();
    assert_eq!(running.window_title, "OFA");
    assert_eq!(running.phase, Phase::Scanning);
    assert_eq!((running.kind, running.trigger), (JobKind::Files, None));
    held.set_phase(Phase::Removing);
    assert_eq!(active().unwrap().phase, Phase::Removing);
    drop(held);
    assert!(active().is_none());
    assert!(claim(start(None)).is_some());
}

#[test]
fn a_claim_passed_on_to_the_run_s_next_claim_queues_nothing() {
    let held = claim(start(Some(Trigger::Schedule))).unwrap();
    held.pass_on();
    assert!(take_pending().is_empty());
    assert!(active().is_none());
}

#[test]
fn dropping_an_unsettled_automatic_run_queues_cancelled() {
    let held = claim(start(Some(Trigger::Schedule))).unwrap();
    let running = active().unwrap();
    drop(held);
    // Dropping only asks the run to stop; it writes nothing itself.
    assert!(running.cancelled());
    let pending = take_pending();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].outcome, Outcome::Cancelled);
    assert_eq!(pending[0].trigger, Trigger::Schedule);
    assert_eq!(pending[0].id, running.id);
    assert_eq!(pending[0].result, JobResult::nothing(JobKind::Files));
    assert!(take_pending().is_empty());
}

#[test]
fn a_settled_automatic_run_queues_only_its_own_record() {
    let mut held = claim(start(Some(Trigger::AfterScan))).unwrap();
    let names: Vec<String> = (0..MAX_RECORD_ITEMS + 3).map(|n| n.to_string()).collect();
    let result = JobResult::Files {
        freed: 10,
        left: 1,
        removed: names.len(),
    };
    held.settle(Outcome::Done, result, names);
    drop(held);
    let pending = take_pending();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].outcome, Outcome::Done);
    assert_eq!(pending[0].result, result);
    assert_eq!(pending[0].items.len(), MAX_RECORD_ITEMS);
    assert_eq!(pending[0].more, 3);
}

#[test]
fn a_manual_run_is_never_recorded() {
    let mut held = claim(start(None)).unwrap();
    held.settle(
        Outcome::Done,
        JobResult::nothing(JobKind::Files),
        Vec::new(),
    );
    drop(held);
    drop(claim(start(None)).unwrap());
    assert!(take_pending().is_empty());
}

#[test]
fn waiting_records_are_bounded_oldest_first() {
    let ids: Vec<_> = (0..MAX_PENDING + 2)
        .map(|_| {
            let held = claim(start(Some(Trigger::Schedule))).unwrap();
            let id = active().unwrap().id;
            drop(held);
            id
        })
        .collect();
    let pending: Vec<_> = take_pending().iter().map(|record| record.id).collect();
    assert_eq!(pending, ids[2..]);
}

/// Whether anything wrote the state since `path`'s lock file was taken
/// away: every write goes through the state lock, which creates it.
fn written_since_cleared(path: &std::path::Path) -> bool {
    path.with_file_name("housekeeping.json.lock").exists()
}

fn clear_lock(path: &std::path::Path) {
    let _ = std::fs::remove_file(path.with_file_name("housekeeping.json.lock"));
}

#[test]
fn a_quiet_check_writes_nothing() {
    let (_dir, path) = state_file();
    // On in the config, never confirmed: off, and no file is made.
    let checked = check_at(&path, &check(at(0)), Vec::new(), || None).unwrap();
    assert_eq!(checked, Checked::Off);
    assert!(!path.exists());
    assert!(!written_since_cleared(&path));
}

#[test]
fn the_check_writes_the_pending_records() {
    let (_dir, path) = state_file();
    let pending = vec![record(JobKind::Files, 4, vec!["a".into()])];
    check_at(&path, &check(at(0)), pending, || None).unwrap();
    let history = read_at(&path).state.history;
    assert_eq!(history.len(), 1);
    assert_eq!(history[0].items, ["a"]);
}

#[test]
fn records_that_could_not_be_written_wait_for_the_next_check() {
    let (_dir, path) = state_file();
    // Not a file this can read: the write fails with an I/O error.
    std::fs::create_dir_all(&path).unwrap();
    let pending = vec![record(JobKind::Files, 5, Vec::new())];
    assert!(check_at(&path, &check(at(0)), pending, || None).is_err());
    let waiting = take_pending();
    assert_eq!(waiting.len(), 1);
    assert_eq!(waiting[0].id, record(JobKind::Files, 5, Vec::new()).id);
}

#[test]
fn records_another_version_s_file_refuses_are_dropped_not_retried() {
    let (_dir, path) = state_file();
    std::fs::write(&path, r#"{"version": 99}"#).unwrap();
    let pending = vec![record(JobKind::Files, 6, Vec::new())];
    assert!(check_at(&path, &check(at(0)), pending, || None).is_err());
    assert!(take_pending().is_empty());
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        r#"{"version": 99}"#
    );
}

#[test]
fn a_flag_turned_off_by_hand_disarms_once_then_writes_nothing() {
    let (_dir, path) = state_file();
    armed(&path);
    let mut off = check(at(0));
    off.scopes.schedule = false;
    off.every_hours = 0;
    clear_lock(&path);
    assert_eq!(
        check_at(&path, &off, Vec::new(), || None).unwrap(),
        Checked::Off
    );
    assert!(written_since_cleared(&path));
    assert!(!read_at(&path).state.consent.files.schedule.armed);
    // Turned on again by hand: still off until confirmed again.
    clear_lock(&path);
    assert_eq!(
        check_at(&path, &check(at(1)), Vec::new(), || None).unwrap(),
        Checked::Off
    );
    assert!(!written_since_cleared(&path));
}

#[test]
fn follow_config_writes_only_a_change() {
    let (_dir, path) = state_file();
    armed(&path);
    let on = check(at(0)).scopes;
    clear_lock(&path);
    assert!(!follow_at(&path, on, Default::default()).unwrap());
    assert!(!written_since_cleared(&path));
    let off = crate::config::AutoScopes::default();
    assert!(follow_at(&path, off, Default::default()).unwrap());
    assert!(!read_at(&path).state.consent.files.schedule.armed);
}

#[test]
fn a_due_job_is_handed_on_without_stamping_it() {
    let (_dir, path) = state_file();
    armed(&path);
    // No battery reading counts as mains.
    let checked = check_at(&path, &check(at(0)), Vec::new(), || None).unwrap();
    assert_eq!(checked, Checked::Due);
    assert_eq!(read_at(&path).state.jobs.files.last_attempt, None);
}

#[test]
fn a_job_not_due_never_reads_the_battery() {
    let (_dir, path) = state_file();
    armed(&path);
    update_at(&path, |state| state.jobs.files.last_attempt = Some(at(-1))).unwrap();
    let checked = check_at(&path, &check(at(0)), Vec::new(), || {
        panic!("the battery is read only when due")
    })
    .unwrap();
    assert!(matches!(checked, Checked::Waiting(_)));
}

#[test]
fn on_battery_the_due_job_is_skipped_and_the_skip_recorded_once() {
    let (_dir, path) = state_file();
    armed(&path);
    let checked = check_at(&path, &check(at(0)), Vec::new(), || Some(true)).unwrap();
    assert_eq!(checked, Checked::Skipped(SkipReason::OnBattery));
    let stamps = read_at(&path).state.jobs.files;
    assert_eq!(stamps.last_attempt, None);
    let skip = stamps.last_skip.unwrap();
    assert_eq!((skip.at, skip.reason), (at(0), SkipReason::OnBattery));
    // The same reason at the next check: nothing new to write.
    clear_lock(&path);
    let checked = check_at(&path, &check(at(5)), Vec::new(), || Some(true)).unwrap();
    assert_eq!(checked, Checked::Skipped(SkipReason::OnBattery));
    assert!(!written_since_cleared(&path));
    // Plugged in: due again.
    let checked = check_at(&path, &check(at(10)), Vec::new(), || Some(false)).unwrap();
    assert_eq!(checked, Checked::Due);
}

#[test]
fn a_skip_after_a_newer_attempt_starts_a_new_streak() {
    let (_dir, path) = state_file();
    armed(&path);
    check_at(&path, &check(at(0)), Vec::new(), || Some(true)).unwrap();
    // Plugged in, it ran at 10; a day later it is on battery again.
    update_at(&path, |state| state.jobs.files.last_attempt = Some(at(10))).unwrap();
    let later = at(10 + 24 * 60);
    let checked = check_at(&path, &check(later), Vec::new(), || Some(true)).unwrap();
    assert_eq!(checked, Checked::Skipped(SkipReason::OnBattery));
    let skip = read_at(&path).state.jobs.files.last_skip.unwrap();
    assert_eq!((skip.at, skip.reason), (later, SkipReason::OnBattery));
}

/// Sets one of the windows' facts.
type SetFact = fn(&mut Facts);

#[test]
fn each_guard_skips_a_due_job_with_its_reason() {
    let cases: &[(SetFact, SkipReason)] = &[
        (|facts| facts.busy = true, SkipReason::Busy),
        (|facts| facts.countdown = true, SkipReason::Countdown),
        (|facts| facts.drawer_open = true, SkipReason::DrawerOpen),
        (|facts| facts.local_peer = false, SkipReason::NoLocalPeer),
    ];
    for &(set, reason) in cases {
        let (_dir, path) = state_file();
        armed(&path);
        let mut guarded = check(at(0));
        set(&mut guarded.facts);
        let checked = check_at(&path, &guarded, Vec::new(), || None).unwrap();
        assert_eq!(checked, Checked::Skipped(reason));
        let skip = read_at(&path).state.jobs.files.last_skip.unwrap();
        assert_eq!(skip.reason, reason);
    }
}

#[test]
fn only_the_automatic_run_in_progress_can_be_cancelled_by_its_id() {
    let person = claim(start(None)).unwrap();
    assert!(
        !cancel(person.id()),
        "a person's run is the drawer's to stop"
    );
    drop(person);
    let auto = claim(start(Some(Trigger::Schedule))).unwrap();
    assert!(!auto.cancel_requested());
    let other: RunId = serde_json::from_value(serde_json::json!(u64::MAX)).unwrap();
    assert!(!cancel(other), "another id names nothing running");
    assert!(cancel(auto.id()));
    assert!(auto.cancel_requested());
    assert!(active().unwrap().cancelled());
}

#[test]
fn a_countdown_says_when_it_ends_and_a_later_phase_clears_it() {
    let auto = claim(start(Some(Trigger::Schedule))).unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    auto.count_down(until);
    let run = active().unwrap();
    assert_eq!(
        (run.phase, run.countdown_until),
        (Phase::Countdown, Some(until))
    );
    auto.set_phase(Phase::Removing);
    assert_eq!(active().unwrap().countdown_until, None);
}
