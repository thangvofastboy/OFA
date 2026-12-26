use super::*;
use crate::housekeeping::run::{MAX_PENDING, active, claim, take_pending};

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
