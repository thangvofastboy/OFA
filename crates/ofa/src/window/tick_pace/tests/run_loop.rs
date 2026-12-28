//! The loop on the test clock: ticks counted per simulated second.

use super::*;
use std::{cell::Cell, rc::Rc};

const FOCUSED: Duration = Duration::from_millis(16);
const UNFOCUSED: Duration = Duration::from_millis(50);

fn profile(active: bool) -> Duration {
    match active {
        true => FOCUSED,
        false => UNFOCUSED,
    }
}

struct Loop {
    ticks: Rc<Cell<usize>>,
    report: Rc<Cell<Report>>,
    wake: async_channel::Sender<()>,
    _task: Task<()>,
}

fn start(cx: &mut gpui::TestAppContext) -> Loop {
    let (wake, woken) = async_channel::bounded(1);
    let ticks = Rc::new(Cell::new(0));
    let report = Rc::new(Cell::new(Report {
        active: true,
        busy: false,
    }));
    let timer = cx.executor();
    let task = cx.foreground_executor().spawn({
        let ticks = ticks.clone();
        let report = report.clone();
        run(timer, woken, profile, move || {
            ticks.set(ticks.get() + 1);
            Some(report.get())
        })
    });
    Loop {
        ticks,
        report,
        wake,
        _task: task,
    }
}

/// Ticks over `span` of simulated time, stepping the clock by a millisecond
/// and running `each` before every step.
fn count(cx: &mut gpui::TestAppContext, l: &Loop, span: Duration, mut each: impl FnMut()) -> usize {
    let before = l.ticks.get();
    for _ in 0..span.as_millis() {
        each();
        cx.executor().advance_clock(Duration::from_millis(1));
        cx.run_until_parked();
    }
    l.ticks.get() - before
}

fn second(cx: &mut gpui::TestAppContext, l: &Loop) -> usize {
    count(cx, l, Duration::from_secs(1), || {})
}

#[gpui::test]
fn a_quiet_window_slows_to_the_idle_tick(cx: &mut gpui::TestAppContext) {
    let l = start(cx);
    // Fast while the start counts as activity.
    assert!(second(cx, &l) >= 55);
    let quiet = second(cx, &l);
    assert!((4..=6).contains(&quiet), "{quiet} ticks in a quiet second");
}

#[gpui::test]
fn a_wake_ticks_at_once_and_keeps_the_fast_pace(cx: &mut gpui::TestAppContext) {
    let l = start(cx);
    second(cx, &l);
    second(cx, &l);
    // Land in the middle of a quiet wait.
    count(cx, &l, Duration::from_millis(60), || {});
    let before = l.ticks.get();
    l.wake.try_send(()).unwrap();
    cx.run_until_parked();
    assert_eq!(l.ticks.get(), before + 1, "the wake ticks without waiting");
    let after = count(cx, &l, QUIET_AFTER - Duration::from_millis(100), || {});
    assert!(after >= 50, "{after} ticks after input");
}

#[gpui::test]
fn a_pending_worker_keeps_the_fast_pace(cx: &mut gpui::TestAppContext) {
    let l = start(cx);
    l.report.set(Report {
        active: true,
        busy: true,
    });
    for _ in 0..3 {
        assert!(second(cx, &l) >= 55);
    }
    l.report.set(Report {
        active: true,
        busy: false,
    });
    second(cx, &l);
    assert!(second(cx, &l) <= 6, "back to idle once the work is done");
}

#[gpui::test]
fn an_unfocused_window_with_updates_stays_at_twenty_ticks(cx: &mut gpui::TestAppContext) {
    let l = start(cx);
    l.report.set(Report {
        active: false,
        busy: true,
    });
    second(cx, &l);
    let unfocused = second(cx, &l);
    assert!((19..=21).contains(&unfocused), "{unfocused}");
}

#[gpui::test]
fn a_storm_of_wakes_never_ticks_faster_than_the_profile(cx: &mut gpui::TestAppContext) {
    let l = start(cx);
    let wake = l.wake.clone();
    let stormy = count(cx, &l, Duration::from_secs(2), || {
        let _ = wake.try_send(());
    });
    assert!(stormy <= 126, "{stormy} ticks in two seconds of wakes");
    assert!(stormy >= 110);
}

#[gpui::test]
fn the_loop_ends_with_its_window(cx: &mut gpui::TestAppContext) {
    let (_wake, woken) = async_channel::bounded(1);
    let ticks = Rc::new(Cell::new(0));
    let timer = cx.executor();
    let task = cx.foreground_executor().spawn({
        let ticks = ticks.clone();
        run(timer, woken, profile, move || {
            ticks.set(ticks.get() + 1);
            None
        })
    });
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(ticks.get(), 1);
    drop(task);
}
