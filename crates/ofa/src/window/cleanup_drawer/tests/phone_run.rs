//! A phone's run now and a cancel by run id: the run keeps the phone's
//! trigger and one id from its scan to its removal, its record carries the
//! device id, and a cancel by that id stops it in the scan, the countdown
//! or the removal, in whichever window holds it.
use super::scheduled::{DELAY, arm, schedule, update, wait, window_on};
use super::*;
use crate::window::cleanup_drawer::scheduled::Refused;
use crate::{
    cleanup::{Outcome, PHONE_DELAY_SECS, RemoveProgress, Selection},
    housekeeping::{self, Trigger, run},
    window::cancel_automatic_cleanup,
};
use auto::{AUTO_REMOVAL, PICK_DELAY};
use removal::{Removal, Requester};

const DEVICE: &str = "a1b2c3d4e5f60718";

fn by_phone() -> Trigger {
    Trigger::PhoneRunNow {
        device_id: DEVICE.to_owned(),
    }
}

fn start(view: &Entity<HerdrWindow>, slot: &'static Slot, cx: &mut VisualTestContext) {
    update(view, cx, |view, window, cx| {
        view.start_auto_cleanup_with(by_phone(), slot, |_| Ok(offered()), window, cx)
    })
    .unwrap();
}

fn scanned(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) {
    tick_until(cx, |cx| {
        view.read_with(cx, |view, _| {
            view.cleanup_drawer
                .as_ref()
                .is_some_and(|drawer| drawer.listing().is_some())
        })
    });
    cx.run_until_parked();
}

/// The seconds left of the phone's countdown, while one runs.
fn phone_left(view: &Entity<HerdrWindow>, cx: &mut VisualTestContext) -> Option<u64> {
    view.read_with(cx, |view, _| {
        match view.cleanup_drawer.as_ref()?.removal.as_ref()? {
            Removal::Pending(pending) if pending.requester == Requester::Auto(by_phone()) => {
                Some(pending.starts_in)
            }
            _ => None,
        }
    })
}

/// Cancels `id` as the phone's route does, from the app.
fn cancel(id: run::RunId, cx: &mut VisualTestContext) -> bool {
    let app: &mut TestAppContext = cx;
    app.update(|cx| cancel_automatic_cleanup(id, cx))
}

fn phone_records() -> Vec<housekeeping::Record> {
    run::take_pending()
        .into_iter()
        .filter(|record| record.trigger == by_phone())
        .collect()
}

#[gpui::test]
fn a_run_now_keeps_one_id_and_the_device_from_scan_to_removal(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm(schedule());
    start(&view, &SLOT, cx);
    let scanning = run::active().unwrap();
    assert_eq!(scanning.trigger, Some(by_phone()));
    assert_eq!(scanning.host, None, "a run now is this machine's only");
    scanned(&view, cx);
    // A phone's run now waits as any phone request does, not the
    // schedule's configured delay.
    let countdown = automatic_countdown_secs(&by_phone(), DELAY);
    assert_eq!(
        phone_left(&view, cx),
        Some(countdown),
        "the countdown the phone was told"
    );
    let counting = run::active().unwrap();
    assert_eq!(
        counting.id, scanning.id,
        "the countdown carries the scan's claim"
    );
    assert_eq!(counting.phase, Phase::Countdown);
    assert!(counting.countdown_until.is_some());
    wait(cx, PHONE_DELAY_SECS);
    let labels = received.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(!labels.is_empty());
    tick_until(cx, |_| run::active().is_none());
    let [record] = &phone_records()[..] else {
        panic!("one run, recorded once");
    };
    assert_eq!(record.id, scanning.id);
    assert_eq!(record.outcome, housekeeping::Outcome::Done);
    assert_eq!(record.host, None);
}

#[gpui::test]
fn a_cancel_by_id_stops_the_scan(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm(schedule());
    start(&view, &SLOT, cx);
    let id = run::active().unwrap().id;
    assert!(cancel(id, cx));
    tick_until(cx, |_| run::active().is_none());
    wait(cx, DELAY + PHONE_DELAY_SECS);
    assert!(received.try_recv().is_err(), "nothing is removed");
    assert_eq!(phone_left(&view, cx), None);
    let [record] = &phone_records()[..] else {
        panic!("the cancelled run is recorded once");
    };
    assert_eq!(record.outcome, housekeeping::Outcome::Cancelled);
}

#[gpui::test]
fn a_cancel_by_id_while_the_ai_picks_ends_the_run_when_the_pick_returns(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm(schedule());
    PICK_DELAY.with(|delay| delay.set(Some(Duration::from_secs(60))));
    start(&view, &SLOT, cx);
    scanned(&view, cx);
    assert!(view.read_with(cx, |view, _| {
        view.cleanup_drawer
            .as_ref()
            .is_some_and(|drawer| matches!(drawer.ai_pick, Some(AiPickState::Running)))
    }));
    let id = run::active().unwrap().id;
    assert!(cancel(id, cx));
    cx.executor().advance_clock(Duration::from_secs(61));
    cx.run_until_parked();
    assert_eq!(phone_left(&view, cx), None, "no countdown after the pick");
    assert!(run::active().is_none());
    wait(cx, PHONE_DELAY_SECS);
    assert!(received.try_recv().is_err(), "nothing is removed");
    let [record] = &phone_records()[..] else {
        panic!("the cancelled run is recorded once");
    };
    assert_eq!(record.outcome, housekeeping::Outcome::Cancelled);
    assert_eq!(record.id, id);
}

#[gpui::test]
fn a_cancel_by_id_stops_the_countdown(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, received) = window_on(cx, &REMOVAL);
    arm(schedule());
    start(&view, &SLOT, cx);
    scanned(&view, cx);
    let id = run::active().unwrap().id;
    assert!(phone_left(&view, cx).is_some());
    // Another id names nothing; the run goes on.
    let other: run::RunId = serde_json::from_value(serde_json::json!(u64::MAX)).unwrap();
    assert!(!cancel(other, cx));
    assert!(phone_left(&view, cx).is_some());
    assert!(cancel(id, cx));
    cx.run_until_parked();
    assert_eq!(phone_left(&view, cx), None);
    assert!(run::active().is_none());
    wait(cx, PHONE_DELAY_SECS);
    assert!(received.try_recv().is_err(), "nothing is removed");
    let [record] = &phone_records()[..] else {
        panic!("the cancelled run is recorded once");
    };
    assert_eq!(record.outcome, housekeeping::Outcome::Cancelled);
    assert_eq!(record.id, id);
}

#[gpui::test]
fn a_cancel_by_id_stops_the_removal(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, _) = window_on(cx, &REMOVAL);
    // A removal that runs until it is asked to stop, then removes nothing.
    let (began, begun) = std::sync::mpsc::channel();
    let run = move |_: Selection, job: &Job<'_, Option<RemoveProgress>>| {
        let _ = began.send(());
        for _ in 0..1000 {
            if job.cancelled() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Outcome::default()
    };
    AUTO_REMOVAL.with(|seam| *seam.borrow_mut() = Some((&REMOVAL, Box::new(run))));
    arm(schedule());
    start(&view, &SLOT, cx);
    scanned(&view, cx);
    wait(cx, PHONE_DELAY_SECS);
    begun.recv_timeout(Duration::from_secs(10)).unwrap();
    let removing = run::active().unwrap();
    assert_eq!(removing.phase, Phase::Removing);
    assert!(cancel(removing.id, cx));
    assert!(run::active().is_some_and(|run| run.cancelled()));
    tick_until(cx, |_| run::active().is_none());
    let [record] = &phone_records()[..] else {
        panic!("the run is recorded once");
    };
    assert_eq!(record.id, removing.id);
}

#[gpui::test]
fn a_run_now_is_refused_while_a_countdown_runs_or_the_drawer_shows(cx: &mut TestAppContext) {
    static SLOT: Slot = Slot::new();
    static REMOVAL: Slot = Slot::new();
    let (view, cx, _) = window_on(cx, &REMOVAL);
    arm(schedule());
    start(&view, &SLOT, cx);
    scanned(&view, cx);
    let again = update(&view, cx, |view, window, cx| {
        view.start_auto_cleanup(by_phone(), window, cx)
    });
    assert_eq!(again, Err(Refused::Countdown));
    update(&view, cx, |view, _, cx| view.cancel_auto_cleanup(false, cx));
    update(&view, cx, |view, _, _| {
        if let Some(drawer) = &mut view.cleanup_drawer {
            drawer.visible = true;
        }
    });
    let shown = update(&view, cx, |view, window, cx| {
        view.start_auto_cleanup(by_phone(), window, cx)
    });
    assert_eq!(shown, Err(Refused::DrawerOpen));
}
