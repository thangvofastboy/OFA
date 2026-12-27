//! A junk process run on the shared claim: its own phases, a run that found
//! nothing leaves no record, a cancelled one records what it stopped, and a
//! run now from Settings reads back as its own trigger.
use super::*;
use crate::housekeeping::run::{active, cancel, claim, take_pending};

/// What a junk run started by `trigger` claims with.
fn junk_start(trigger: Trigger) -> Start {
    Start {
        kind: JobKind::Processes,
        phase: Phase::Sampling,
        ..start(Some(trigger))
    }
}

#[test]
fn a_junk_run_moves_from_sampling_to_stopping() {
    let claimed = claim(junk_start(Trigger::Schedule)).unwrap();
    let run = active().unwrap();
    assert_eq!((run.kind, run.phase), (JobKind::Processes, Phase::Sampling));
    claimed.set_phase(Phase::Stopping);
    assert_eq!(active().unwrap().phase, Phase::Stopping);
    let names: Vec<_> = [Phase::Sampling, Phase::Stopping]
        .into_iter()
        .map(|phase| serde_json::to_value(phase).unwrap())
        .collect();
    assert_eq!(names, ["sampling", "stopping"]);
}

#[test]
fn a_discarded_run_records_nothing_and_lets_the_claim_go() {
    let claimed = claim(junk_start(Trigger::Schedule)).unwrap();
    claimed.discard();
    assert!(take_pending().is_empty());
    assert!(active().is_none());
    // The claim is free for the next run.
    assert!(claim(junk_start(Trigger::Schedule)).is_some());
}

#[test]
fn a_cancelled_junk_run_records_what_it_stopped() {
    let mut claimed = claim(junk_start(Trigger::Schedule)).unwrap();
    assert!(cancel(claimed.id()));
    assert!(claimed.cancel_requested());
    let stopped = JobResult::Processes {
        forced: 1,
        left: 3,
        memory: 1 << 30,
        stopped: 2,
    };
    claimed.settle(
        Outcome::Cancelled,
        stopped,
        vec!["vite (closed pane)".into(), "jest (closed pane)".into()],
    );
    drop(claimed);
    let pending = take_pending();
    assert_eq!(pending.len(), 1);
    assert_eq!(pending[0].kind, JobKind::Processes);
    assert_eq!(pending[0].outcome, Outcome::Cancelled);
    assert_eq!(pending[0].result, stopped);
    assert_eq!(pending[0].items.len(), 2);
}

#[test]
fn a_run_now_from_settings_is_its_own_trigger() {
    let mut claimed = claim(junk_start(Trigger::RunNow)).unwrap();
    claimed.settle(
        Outcome::Done,
        JobResult::nothing(JobKind::Processes),
        Vec::new(),
    );
    drop(claimed);
    let pending = take_pending();
    assert_eq!(pending[0].trigger, Trigger::RunNow);
    let value = serde_json::to_value(&pending[0]).unwrap();
    assert_eq!(value["trigger"], serde_json::json!({ "by": "run_now" }));
    let back: Record = serde_json::from_value(value).unwrap();
    assert_eq!(back.trigger, Trigger::RunNow);
}
