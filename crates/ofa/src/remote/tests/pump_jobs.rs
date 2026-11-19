//! A phone told the app did not answer may retry; the job it gave up on must
//! not run later and type or approve a second time.

use crate::remote::pump::{Job, Op, next_job};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

fn job(
    deadline: Instant,
) -> (
    Job,
    mpsc::Receiver<Result<crate::remote::pump::Answer, crate::remote::api::Failure>>,
) {
    let (reply, wait) = mpsc::sync_channel(1);
    (
        Job {
            op: Op::Agents,
            reply,
            deadline,
        },
        wait,
    )
}

#[test]
fn a_job_past_its_deadline_is_dropped_unrun() {
    let now = Instant::now();
    let (calls, inbox) = mpsc::sync_channel(4);
    let (late, _) = job(now - Duration::from_millis(1));
    let (due, _) = job(now + Duration::from_secs(5));
    calls.send(late).unwrap();
    calls.send(due).unwrap();
    let next = next_job(&inbox, now).unwrap();
    assert!(next.deadline > now, "the expired job ran");
    assert!(next_job(&inbox, now).is_err(), "nothing else is waiting");
}
