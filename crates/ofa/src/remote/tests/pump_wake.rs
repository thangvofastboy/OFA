//! The pump answers a phone's call when it is queued, and sleeps otherwise,
//! rather than waking the UI thread on a timer.

use crate::remote::{
    api::Failure,
    pump::{Answer, Job, Op, pump},
};
use std::{
    sync::mpsc,
    time::{Duration, Instant},
};

type Reply = mpsc::Receiver<Result<Answer, Failure>>;

fn queue(jobs: &mpsc::SyncSender<Job>) -> Reply {
    let (reply, wait) = mpsc::sync_channel(1);
    jobs.send(Job {
        op: Op::Agents,
        reply,
        deadline: Instant::now() + Duration::from_secs(60),
    })
    .unwrap();
    wait
}

#[gpui::test]
fn a_queued_call_is_answered_without_any_timer_firing(cx: &mut gpui::TestAppContext) {
    let (jobs, calls) = mpsc::sync_channel(16);
    let (wake, woken) = async_channel::bounded(1);
    cx.update(|cx| pump(calls, woken, cx));
    cx.run_until_parked();
    let answer = queue(&jobs);
    cx.run_until_parked();
    assert!(
        answer.try_recv().is_err(),
        "answered before it was announced"
    );
    wake.try_send(()).unwrap();
    // The test clock never moves: only the wake can have run the call.
    cx.run_until_parked();
    assert!(answer.try_recv().is_ok(), "the call was not answered");
}

#[gpui::test]
fn one_wake_answers_a_burst_larger_than_a_batch(cx: &mut gpui::TestAppContext) {
    let (jobs, calls) = mpsc::sync_channel(16);
    let (wake, woken) = async_channel::bounded(1);
    cx.update(|cx| pump(calls, woken, cx));
    let answers: Vec<Reply> = (0..12).map(|_| queue(&jobs)).collect();
    wake.try_send(()).unwrap();
    // A second wake coalesces into the first.
    assert!(wake.try_send(()).is_err());
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(10));
    cx.run_until_parked();
    for answer in &answers {
        assert!(answer.try_recv().is_ok(), "a call was left behind");
    }
}

#[gpui::test]
fn the_pump_ends_with_its_backend(cx: &mut gpui::TestAppContext) {
    let (jobs, calls) = mpsc::sync_channel(16);
    let (wake, woken) = async_channel::bounded(1);
    cx.update(|cx| pump(calls, woken, cx));
    cx.run_until_parked();
    drop(wake);
    cx.run_until_parked();
    // The pump let go of its calls when it ended, so none can be queued.
    let (reply, _) = mpsc::sync_channel(1);
    let late = Job {
        op: Op::Agents,
        reply,
        deadline: Instant::now() + Duration::from_secs(60),
    };
    assert!(jobs.send(late).is_err(), "the pump is still running");
}
